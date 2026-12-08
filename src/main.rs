// Lucerna: filtro luce blu in stile redshift per COSMIC (e qualsiasi DE).
// COSMIC non espone la gamma ai client Wayland, quindi agisce sul monitor via DDC/CI,
// scalando i guadagni R/G/B (VCP 0x16/0x18/0x1A) secondo la temperatura di colore.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

use chrono::{DateTime, Local, NaiveDate, NaiveTime, Timelike};
use ddc_hi::{Ddc, Display};
use ksni::blocking::TrayMethods;
use serde::{Deserialize, Serialize};
use sunrise::{Coordinates, SolarDay, SolarEvent};

const GAINS: [u8; 3] = [0x16, 0x18, 0x1A]; // MCCS: video gain rosso, verde, blu
const MODES: [Mode; 4] = [Mode::Auto, Mode::Fixed, Mode::On, Mode::Off];
const NIGHT_TEMPS: [u32; 6] = [2700, 3000, 3500, 4000, 4500, 5000];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Auto,
    Fixed,
    On,
    Off,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
struct Config {
    mode: Mode,
    latitude: f64,
    longitude: f64,
    day_temp: u32,
    night_temp: u32,
    night_start: String, // "HH:MM", usato solo con mode = "fixed"
    night_end: String,
    transition_min: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Auto,
            latitude: 40.85, // Napoli
            longitude: 14.27,
            day_temp: 6500,
            night_temp: 3500,
            night_start: "21:00".into(),
            night_end: "07:00".into(),
            transition_min: 40,
        }
    }
}

fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

fn autostart_path() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config").join("autostart/lucerna.desktop")
}

fn toggle_autostart() -> std::io::Result<()> {
    let path = autostart_path();
    if path.exists() {
        return fs::remove_file(path);
    }
    // dentro l'AppImage current_exe punta al mount temporaneo: serve il file .AppImage vero
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).map_or_else(std::env::current_exe, Ok)?;
    // shortcut: niente escape di " \ $ ` nel percorso, da aggiungere se capita un percorso così
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Lucerna\nComment=Filtro luce blu via DDC/CI\nExec=\"{}\"\nTerminal=false\n",
        exe.display()
    );
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, entry)
}

fn read_config(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

// shortcut: riscrive il file da zero e perde eventuali commenti, passare a toml_edit se serve conservarli
fn save_config(path: &Path, cfg: &Config) {
    let res = fs::create_dir_all(path.parent().unwrap()).and_then(|_| fs::write(path, toml::to_string_pretty(cfg).unwrap()));
    if let Err(e) = res {
        eprintln!("lucerna: impossibile salvare {}: {e}", path.display());
    }
}

/// Modalità dopo un clic sull'icona: giorno se ora è notte, notte se ora è giorno.
/// Da alba/tramonto o orari fissi decide la temperatura attuale (più vicina a quale estremo).
fn click_mode(cfg: &Config, temp: u32) -> Mode {
    let night_now = match cfg.mode {
        Mode::On => true,
        Mode::Off => false,
        Mode::Auto | Mode::Fixed => temp.abs_diff(cfg.night_temp) < temp.abs_diff(cfg.day_temp),
    };
    if night_now { Mode::Off } else { Mode::On }
}

fn minutes(t: NaiveTime) -> f64 {
    t.num_seconds_from_midnight() as f64 / 60.0
}

/// 0 = giorno, 1 = notte piena. Rampe lineari di `ramp` minuti centrate su inizio e fine notte;
/// la notte può scavalcare la mezzanotte.
fn night_level(now: f64, start: f64, end: f64, ramp: f64) -> f64 {
    let ramp = ramp.max(1.0);
    let since = (now - start + ramp / 2.0).rem_euclid(1440.0); // minuti dall'inizio della rampa serale
    let len = ((end - start).rem_euclid(1440.0) + ramp).min(1440.0);
    if since >= len { 0.0 } else { (since / ramp).min((len - since) / ramp).min(1.0) }
}

fn sun_times(cfg: &Config, date: NaiveDate) -> Result<(f64, f64), String> {
    let coord = Coordinates::new(cfg.latitude, cfg.longitude).ok_or("latitudine/longitudine non valide")?;
    let day = SolarDay::new(coord, date);
    // shortcut: niente gestione di notte o giorno polare, basta per latitudini sotto i ~65°
    let at = |e| day.event_time(e).map(|t| minutes(t.with_timezone(&Local).time())).ok_or("alba/tramonto non calcolabili");
    Ok((at(SolarEvent::Sunset)?, at(SolarEvent::Sunrise)?))
}

fn parse_hm(s: &str) -> Result<f64, String> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").map(minutes).map_err(|_| format!("orario non valido: {s:?} (formato HH:MM)"))
}

fn target_temp(cfg: &Config, now: DateTime<Local>) -> Result<u32, String> {
    let (start, end) = match cfg.mode {
        Mode::On => return Ok(cfg.night_temp),
        Mode::Off => return Ok(cfg.day_temp),
        Mode::Fixed => (parse_hm(&cfg.night_start)?, parse_hm(&cfg.night_end)?),
        Mode::Auto => sun_times(cfg, now.date_naive())?,
    };
    let lvl = night_level(minutes(now.time()), start, end, cfg.transition_min as f64);
    Ok((cfg.day_temp as f64 + (cfg.night_temp as f64 - cfg.day_temp as f64) * lvl).round() as u32)
}

/// Fattori R,G,B in 0..=1, con 6500 K = (1,1,1). Approssimazione del corpo nero di Tanner Helland.
fn rgb_factors(kelvin: u32) -> [f64; 3] {
    fn raw(k: f64) -> [f64; 3] {
        let t = k / 100.0;
        let r = if t <= 66.0 { 255.0 } else { 329.698727446 * (t - 60.0).powf(-0.1332047592) };
        let g = if t <= 66.0 { 99.4708025861 * t.ln() - 161.1195681661 } else { 288.1221695283 * (t - 60.0).powf(-0.0755148492) };
        let b = if t >= 66.0 {
            255.0
        } else if t <= 19.0 {
            0.0
        } else {
            138.5177312231 * (t - 10.0).ln() - 305.0447927307
        };
        [r, g, b].map(|c| c.clamp(0.0, 255.0))
    }
    let (c, n) = (raw(kelvin.clamp(1000, 40000) as f64), raw(6500.0));
    [0, 1, 2].map(|i| (c[i] / n[i]).min(1.0))
}

struct Monitor {
    display: Display,
    key: String,
    base: [u16; 3],         // guadagni originali, da ripristinare all'uscita
    last: Option<[u16; 3]>, // ultimi valori scritti, per non riscrivere la NVRAM del monitor a vuoto
}

type Baselines = HashMap<String, [u16; 3]>;

fn open_monitors(saved: &mut Baselines) -> Vec<Monitor> {
    let mut out = Vec::new();
    for mut display in Display::enumerate() {
        let i = &display.info;
        let serial = i.serial_number.clone().or(i.serial.map(|s| s.to_string())).unwrap_or_default();
        let key = format!("{} {} {serial}", i.manufacturer_id.clone().unwrap_or_default(), i.model_name.clone().unwrap_or_default());
        // una baseline già salvata vuol dire che l'ultima uscita non è stata pulita: i valori attuali sono quelli scaldati
        let base = match saved.get(&key) {
            Some(b) => *b,
            None => {
                let read: Result<Vec<u16>, _> = GAINS.iter().map(|&c| display.handle.get_vcp_feature(c).map(|v| v.value())).collect();
                match read {
                    Ok(v) => [v[0], v[1], v[2]],
                    Err(e) => {
                        eprintln!("lucerna: {key}: guadagni RGB non leggibili via DDC/CI, salto ({e})");
                        continue;
                    }
                }
            }
        };
        saved.insert(key.clone(), base);
        eprintln!("lucerna: monitor {key}, guadagni originali {base:?}");
        out.push(Monitor { display, key, base, last: None });
    }
    out
}

fn apply(monitors: &mut [Monitor], f: [f64; 3]) {
    for m in monitors {
        let want = [0, 1, 2].map(|i| (m.base[i] as f64 * f[i]).round() as u16);
        let mut ok = true;
        for i in 0..3 {
            if m.last.is_some_and(|l| l[i] == want[i]) {
                continue;
            }
            if let Err(e) = m.display.handle.set_vcp_feature(GAINS[i], want[i]) {
                eprintln!("lucerna: {}: scrittura DDC/CI fallita ({e})", m.key);
                ok = false;
                break;
            }
        }
        m.last = ok.then_some(want);
    }
}

fn save_baselines(path: &Path, saved: &Baselines) {
    let res = if saved.is_empty() {
        fs::remove_file(path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    } else {
        fs::create_dir_all(path.parent().unwrap()).and_then(|_| fs::write(path, toml::to_string(saved).unwrap()))
    };
    if let Err(e) = res {
        eprintln!("lucerna: impossibile aggiornare {}: {e}", path.display());
    }
}

enum Msg {
    Changed,
    Quit,
}

struct Tray {
    cfg: Config,
    cfg_path: PathBuf,
    temp: u32,
    monitors: usize,
    tx: mpsc::Sender<Msg>,
}

impl Tray {
    fn changed(&mut self) {
        save_config(&self.cfg_path, &self.cfg);
        let _ = self.tx.send(Msg::Changed);
    }
}

/// Disco del colore della temperatura attuale, grigio se spento. ARGB32 big-endian.
fn icon(temp: u32, off: bool) -> ksni::Icon {
    const S: i32 = 32;
    let fill = if off { [0.55; 3] } else { rgb_factors(temp) };
    let mut data = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            let d = ((x as f64 + 0.5 - 16.0).powi(2) + (y as f64 + 0.5 - 16.0).powi(2)).sqrt();
            let alpha = (13.0 - d).clamp(0.0, 1.0);
            let shade = if d > 11.5 { 0.6 } else { 1.0 }; // bordo più scuro, visibile anche su pannelli chiari
            data.push((alpha * 255.0) as u8);
            data.extend(fill.map(|c| (c * shade * 255.0) as u8));
        }
    }
    ksni::Icon { width: S, height: S, data }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "lucerna".into()
    }
    fn title(&self) -> String {
        "Lucerna".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![icon(self.temp, self.cfg.mode == Mode::Off)]
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.cfg.mode = click_mode(&self.cfg, self.temp);
        self.changed();
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: format!("Lucerna · {} K", self.temp), ..Default::default() }
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let status = match self.monitors {
            0 => format!("{} K · nessun monitor DDC/CI", self.temp),
            n => format!("{} K · {n} monitor", self.temp),
        };
        let fixed = format!("Orari fissi ({}–{})", self.cfg.night_start, self.cfg.night_end);
        let radio = |label: &str| RadioItem { label: label.into(), ..Default::default() };
        vec![
            StandardItem { label: status, enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            RadioGroup {
                selected: MODES.iter().position(|&m| m == self.cfg.mode).unwrap_or(0),
                select: Box::new(|t: &mut Self, i| {
                    t.cfg.mode = MODES[i];
                    t.changed();
                }),
                options: vec![radio("Alba e tramonto"), radio(&fixed), radio("Sempre attivo"), radio("Spento")],
            }
            .into(),
            SubMenu {
                label: "Temperatura notturna".into(),
                submenu: vec![
                    RadioGroup {
                        selected: NIGHT_TEMPS.iter().position(|&k| k == self.cfg.night_temp).unwrap_or(usize::MAX),
                        select: Box::new(|t: &mut Self, i| {
                            t.cfg.night_temp = NIGHT_TEMPS[i];
                            t.changed();
                        }),
                        options: NIGHT_TEMPS.iter().map(|k| radio(&format!("{k} K"))).collect(),
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Modifica impostazioni…".into(),
                activate: Box::new(|t: &mut Self| {
                    if let Err(e) = std::process::Command::new("xdg-open").arg(&t.cfg_path).spawn() {
                        eprintln!("lucerna: xdg-open: {e}");
                    }
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Avvia all'accesso".into(),
                checked: autostart_path().exists(),
                activate: Box::new(|_: &mut Self| {
                    if let Err(e) = toggle_autostart() {
                        eprintln!("lucerna: avvio automatico: {e}");
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Esci".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Msg::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn main() {
    let cfg_path = xdg_dir("XDG_CONFIG_HOME", ".config").join("lucerna/config.toml");
    let state_path = xdg_dir("XDG_STATE_HOME", ".local/state").join("lucerna/baseline.toml");

    let mut cfg = match read_config(&cfg_path) {
        Ok(c) => c,
        Err(_) if !cfg_path.exists() => {
            let c = Config::default();
            save_config(&cfg_path, &c);
            c
        }
        Err(e) => {
            eprintln!("lucerna: {e}; uso i valori predefiniti finché il file non torna valido");
            Config::default()
        }
    };

    let mut saved: Baselines = fs::read_to_string(&state_path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    let mut monitors = open_monitors(&mut saved);
    save_baselines(&state_path, &saved); // prima di toccare qualsiasi guadagno
    if monitors.is_empty() {
        eprintln!("lucerna: nessun monitor DDC/CI utilizzabile (modulo i2c-dev caricato? permessi su /dev/i2c-*?)");
    }

    let (tx, rx) = mpsc::channel();
    let quit_tx = tx.clone();
    ctrlc::set_handler(move || {
        let _ = quit_tx.send(Msg::Quit);
    })
    .expect("gestore dei segnali");

    let tray = Tray { cfg: cfg.clone(), cfg_path: cfg_path.clone(), temp: cfg.day_temp, monitors: monitors.len(), tx };
    // all'avvio automatico il pannello di COSMIC può non essere ancora pronto: aspetta il watcher invece di fallire
    let handle = tray.assume_sni_available(true).spawn().map_err(|e| eprintln!("lucerna: icona nella tray non disponibile ({e})")).ok();

    loop {
        match read_config(&cfg_path) {
            Ok(c) => cfg = c,
            Err(e) if cfg_path.exists() => eprintln!("lucerna: {e}"), // file a metà modifica: tengo l'ultima config buona
            Err(_) => {}
        }
        let temp = target_temp(&cfg, Local::now()).unwrap_or_else(|e| {
            eprintln!("lucerna: {e}");
            cfg.day_temp
        });
        apply(&mut monitors, rgb_factors(temp));
        if let Some(h) = &handle {
            let c = cfg.clone();
            h.update(move |t| {
                t.cfg = c;
                t.temp = temp;
            });
        }
        if let Ok(Msg::Quit) = rx.recv_timeout(Duration::from_secs(60)) {
            break;
        }
    }

    for m in &mut monitors {
        m.last = None;
    }
    apply(&mut monitors, [1.0; 3]);
    for m in &monitors {
        if m.last == Some(m.base) {
            saved.remove(&m.key);
        }
    }
    save_baselines(&state_path, &saved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn night_ramp_wraps_midnight() {
        let (dusk, dawn, ramp) = (17.0 * 60.0, 7.0 * 60.0, 60.0);
        let at = |h: f64| night_level(h * 60.0, dusk, dawn, ramp);
        assert_eq!(at(10.0), 0.0);
        assert_eq!(at(16.0), 0.0);
        assert!((at(16.75) - 0.25).abs() < 1e-9);
        assert!((at(17.0) - 0.5).abs() < 1e-9);
        assert_eq!(at(18.0), 1.0);
        assert_eq!(at(3.0), 1.0);
        assert!((at(7.25) - 0.25).abs() < 1e-9);
        assert_eq!(at(7.5), 0.0);
        // notte che non scavalca la mezzanotte
        assert_eq!(night_level(2.0 * 60.0, 60.0, 300.0, 30.0), 1.0);
        assert_eq!(night_level(12.0 * 60.0, 60.0, 300.0, 30.0), 0.0);
    }

    #[test]
    fn factors_neutral_at_6500_and_warm_below() {
        assert_eq!(rgb_factors(6500), [1.0, 1.0, 1.0]);
        let [r, g, b] = rgb_factors(3500);
        assert!(r == 1.0 && g < r && b < g && b > 0.3, "{r} {g} {b}");
        assert!(rgb_factors(2700)[2] < b);
        assert!(rgb_factors(9000).iter().all(|&c| c <= 1.0));
    }

    #[test]
    fn modes_pick_the_right_temperature() {
        let night = Local.with_ymd_and_hms(2026, 11, 27, 23, 30, 0).unwrap();
        let noon = Local.with_ymd_and_hms(2026, 11, 27, 12, 0, 0).unwrap();
        let mut c = Config::default();
        assert_eq!(target_temp(&c, night).unwrap(), 3500); // auto, Napoli
        assert_eq!(target_temp(&c, noon).unwrap(), 6500);
        c.mode = Mode::Fixed;
        assert_eq!(target_temp(&c, night).unwrap(), 3500);
        assert_eq!(target_temp(&c, noon).unwrap(), 6500);
        c.night_start = "25:00".into();
        assert!(target_temp(&c, noon).is_err());
        c.mode = Mode::On;
        assert_eq!(target_temp(&c, noon).unwrap(), 3500);
        c.mode = Mode::Off;
        assert_eq!(target_temp(&c, night).unwrap(), 6500);
    }

    #[test]
    fn click_alternates_night_and_day() {
        let mut c = Config::default();
        assert_eq!(click_mode(&c, 3500), Mode::Off); // auto, di notte
        assert_eq!(click_mode(&c, 6500), Mode::On); // auto, di giorno
        assert_eq!(click_mode(&c, 4200), Mode::Off); // a metà della rampa, già più notte che giorno
        c.mode = Mode::On;
        assert_eq!(click_mode(&c, 6500), Mode::Off); // conta la modalità, non la temperatura non ancora aggiornata
        c.mode = Mode::Off;
        assert_eq!(click_mode(&c, 3500), Mode::On);
    }

    #[test]
    fn partial_config_fills_defaults() {
        let c: Config = toml::from_str("mode = \"on\"\nnight_temp = 3000").unwrap();
        assert_eq!((c.mode, c.night_temp, c.day_temp), (Mode::On, 3000, 6500));
        assert_eq!(toml::from_str::<Config>(&toml::to_string_pretty(&c).unwrap()).unwrap(), c);
    }
}
