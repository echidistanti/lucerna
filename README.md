# Lucerna

Filtro luce blu in stile [redshift](https://github.com/jonls/redshift) per il desktop COSMIC, con icona nella tray e temperatura di colore che segue alba e tramonto oppure orari fissi.

Funziona con qualsiasi desktop Linux, Wayland o X11, perché non passa dal compositor: regola i colori direttamente sul monitor, via DDC/CI.

- [Perché DDC/CI](#perché-ddcci)
- [Requisiti](#requisiti)
- [Permessi su /dev/i2c](#permessi-su-devi2c)
- [Installazione](#installazione)
- [Uso](#uso)
- [Configurazione](#configurazione)
- [Come funziona](#come-funziona)
- [File creati](#file-creati)
- [Limiti noti](#limiti-noti)
- [Problemi comuni](#problemi-comuni)
- [Compilare](#compilare)

## Perché DDC/CI

Redshift, gammastep e wlsunset cambiano la tabella gamma della scheda video. Su Wayland possono farlo solo se il compositor offre il protocollo `wlr-gamma-control-unstable-v1`, e cosmic-comp non lo offre: la PR che lo aggiungeva è stata chiusa senza merge e il Night Light integrato in COSMIC è ancora una richiesta aperta (novembre 2026). Il compositor tiene la scheda video in esclusiva, quindi nemmeno un programma con accesso diretto a DRM può cambiare la gamma mentre la sessione è attiva.

DDC/CI è il canale con cui il computer parla al monitor attraverso il cavo (HDMI, DisplayPort, DVI). Fra i comandi standard (MCCS) ci sono i guadagni dei tre canali colore:

| Codice VCP | Significato |
|---|---|
| `0x16` | guadagno rosso |
| `0x18` | guadagno verde |
| `0x1A` | guadagno blu |

Lucerna abbassa verde e blu in proporzione alla temperatura scelta. È lo stesso effetto di un filtro gamma, ottenuto dentro il monitor.

## Requisiti

- Linux x86_64 con glibc 2.39 o più recente (Fedora 41+, Ubuntu 24.04+, Debian 13+).
- Un **monitor esterno** con DDC/CI. Lo schermo interno dei portatili non lo supporta.
- DDC/CI attivo nel menu del monitor (OSD); su molti modelli è attivo di default.
- Monitor in modalità colore **Utente/Custom**. Con i preset di fabbrica (Standard, Cinema, Gioco, sRGB…) molti monitor ignorano i guadagni RGB.
- Un'area di notifica che supporti StatusNotifierItem per l'icona: COSMIC, KDE Plasma, GNOME con l'estensione AppIndicator, Waybar, ecc.
- `ddcutil`, per i permessi e per le verifiche.

Provato su Fedora con COSMIC (Wayland), grafica integrata AMD, un monitor esterno.

## Permessi su /dev/i2c

Il monitor si raggiunge dai dispositivi `/dev/i2c-*`, che di default sono accessibili solo a root. Senza permessi Lucerna mostra "nessun monitor DDC/CI" e `ddcutil` risponde `Permission denied`.

**1. Installa ddcutil.** Porta con sé la regola udev `/usr/lib/udev/rules.d/60-ddcutil-i2c.rules`, che con il tag `uaccess` dà all'utente della sessione grafica l'accesso ai bus i2c della scheda video.

```sh
sudo dnf install ddcutil        # Fedora
sudo apt install ddcutil        # Debian, Ubuntu
```

Se `ls /dev/i2c-*` non trova nulla, manca il modulo del kernel:

```sh
sudo modprobe i2c-dev
echo i2c-dev | sudo tee /etc/modules-load.d/i2c-dev.conf   # a ogni avvio
```

**2. Applica la regola ai dispositivi che esistono già** (in alternativa, riavvia):

```sh
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=i2c-dev
```

**3. Verifica.** Al posto di `$USER` deve comparire il tuo nome utente con `rw-`:

```sh
getfacl /dev/i2c-0 | grep $USER
ddcutil detect
ddcutil getvcp 16 18 1A         # devono arrivare tre valori, uno per canale
```

**Se il passo 2 non basta** (distribuzioni senza `uaccess`, sessioni remote), usa un gruppo dedicato:

```sh
sudo groupadd --system i2c
sudo usermod -aG i2c $USER
echo 'KERNEL=="i2c-[0-9]*", GROUP="i2c", MODE="0660"' | sudo tee /etc/udev/rules.d/45-i2c.rules
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=i2c-dev
```

Poi esci dalla sessione e rientra, perché l'appartenenza al gruppo vale dal login successivo. Questa regola dà accesso a tutti i bus i2c, compresi quelli che non portano a un monitor.

## Installazione

Scarica `Lucerna-<versione>-x86_64.AppImage` dalle [release](../../releases), poi:

```sh
chmod +x Lucerna-*-x86_64.AppImage
./Lucerna-*-x86_64.AppImage &
```

Per l'avvio a ogni login spunta **Avvia all'accesso** nel menu dell'icona. La voce crea `~/.config/autostart/lucerna.desktop` con il percorso del file .AppImage: se sposti il file, togli e rimetti la spunta.

Le AppImage richiedono FUSE (`fusermount3`), già presente su Fedora e sulle distribuzioni recenti.

## Uso

L'icona è un disco del colore della temperatura attuale: bianco di giorno, arancio di notte, grigio quando Lucerna è spenta. Passandoci sopra il puntatore si legge la temperatura in kelvin.

Voci del menu:

| Voce | Effetto |
|---|---|
| *3500 K · 1 monitor* | Riga informativa: temperatura applicata e monitor raggiunti via DDC/CI. |
| **Alba e tramonto** | Notte dal tramonto all'alba, calcolati ogni giorno per latitudine e longitudine. |
| **Orari fissi (21:00–07:00)** | Notte fra `night_start` e `night_end` della configurazione. |
| **Sempre attivo** | Temperatura notturna fissa, a qualsiasi ora. |
| **Spento** | Guadagni originali del monitor. |
| **Temperatura notturna** | 2700, 3000, 3500, 4000, 4500 o 5000 K. Altri valori si impostano nel file. |
| **Modifica impostazioni…** | Apre il file di configurazione con l'editor predefinito (`xdg-open`). |
| **Avvia all'accesso** | Aggiunge o toglie l'avvio automatico. |
| **Esci** | Ripristina i guadagni originali e chiude. |

Le scelte fatte dal menu vengono salvate subito nel file di configurazione e si applicano entro un secondo.

## Configurazione

File: `~/.config/lucerna/config.toml` (oppure `$XDG_CONFIG_HOME/lucerna/config.toml`). Viene creato al primo avvio con questi valori:

```toml
mode = "auto"
latitude = 40.85
longitude = 14.27
day_temp = 6500
night_temp = 3500
night_start = "21:00"
night_end = "07:00"
transition_min = 40
```

| Chiave | Valori | Significato |
|---|---|---|
| `mode` | `auto`, `fixed`, `on`, `off` | Alba e tramonto, orari fissi, sempre attivo, spento. |
| `latitude` | da -90 a 90 | Gradi decimali, nord positivo. Il default è Napoli. |
| `longitude` | da -180 a 180 | Gradi decimali, est positivo. |
| `day_temp` | kelvin | Temperatura di giorno. A 6500 K il monitor resta come l'hai regolato tu. |
| `night_temp` | kelvin, da 1000 | Temperatura di notte. Sotto 1900 K il blu si spegne del tutto. |
| `night_start` | `"HH:MM"` | Inizio della notte con `mode = "fixed"`. |
| `night_end` | `"HH:MM"` | Fine della notte con `mode = "fixed"`. Può cadere dopo mezzanotte. |
| `transition_min` | minuti | Durata della sfumatura, centrata sull'inizio e sulla fine della notte. |

Le chiavi mancanti prendono il valore di default. Lucerna rilegge il file ogni minuto, quindi le modifiche a mano non richiedono un riavvio. Se il file contiene un errore, Lucerna continua con l'ultima configurazione valida e scrive l'errore sullo standard error.

Quando salvi dal menu il file viene riscritto da zero e gli eventuali commenti si perdono.

## Come funziona

Ogni 60 secondi, e subito dopo una scelta dal menu, Lucerna:

1. **Calcola il livello di notte**, da 0 (giorno) a 1 (notte piena). In modalità `auto` l'alba e il tramonto della data locale vengono dalla crate [`sunrise`](https://crates.io/crates/sunrise); in `fixed` dagli orari della configurazione. Il passaggio è una rampa lineare lunga `transition_min`: con 40 minuti e tramonto alle 16:40, la sfumatura va dalle 16:20 alle 17:00 ed è a metà esatta al tramonto.
2. **Ricava la temperatura**, interpolando linearmente fra `day_temp` e `night_temp`.
3. **Converte la temperatura in tre fattori R, G, B** fra 0 e 1, con l'approssimazione del corpo nero di Tanner Helland, normalizzata in modo che 6500 K dia esattamente (1, 1, 1). A 3500 K i fattori sono circa 1,00 / 0,76 / 0,56.
4. **Scrive i guadagni**: valore originale del monitor × fattore, arrotondato. Scrive solo i canali il cui valore è cambiato, perché il monitor salva i guadagni nella sua memoria interna e ogni scrittura la consuma un po'. In una giornata tipica sono qualche decina di scritture, concentrate nelle sfumature.

### Valori originali e ripristino

All'avvio Lucerna legge i guadagni di ogni monitor e li salva in `~/.local/state/lucerna/baseline.toml` **prima** di modificare qualsiasi cosa. All'uscita (menu Esci, logout, `SIGTERM`, `SIGINT`, `SIGHUP`) li riscrive sul monitor e cancella il file.

Se Lucerna viene chiusa senza poter ripristinare (`kill -9`, crash, mancanza di corrente), il monitor resta scaldato e il file resta su disco. All'avvio successivo Lucerna usa i valori salvati nel file, non quelli scaldati che legge dal monitor, e all'uscita successiva li ripristina correttamente.

I monitor sono identificati da produttore, modello e numero di serie letti dall'EDID.

## File creati

| Percorso | Contenuto |
|---|---|
| `~/.config/lucerna/config.toml` | Configurazione. |
| `~/.local/state/lucerna/baseline.toml` | Guadagni originali; esiste solo mentre Lucerna gira o dopo un'uscita non pulita. |
| `~/.config/autostart/lucerna.desktop` | Solo con **Avvia all'accesso** spuntato. |

Per disinstallare: togli la spunta da **Avvia all'accesso**, esci, cancella l'AppImage e la cartella `~/.config/lucerna`.

## Limiti noti

- Solo monitor esterni con DDC/CI. Lo schermo interno dei portatili non cambia.
- I monitor vengono cercati solo all'avvio: un monitor collegato dopo richiede di riavviare Lucerna.
- Se cambi i guadagni RGB dall'OSD mentre Lucerna gira, all'uscita vengono riportati ai valori letti all'avvio.
- Due monitor identici senza numero di serie nell'EDID condividono la stessa voce nel file dei valori originali.
- Oltre i circoli polari, nei giorni senza alba o senza tramonto, la modalità `auto` non è gestita: usa `fixed`.
- La voce **Avvia all'accesso** non gestisce percorsi che contengono `"`, `\`, `$` o `` ` ``.
- Con monitor in standby o spenti le scritture DDC falliscono e vengono ritentate ogni minuto, con un messaggio d'errore ogni volta.
- La resa dei colori dipende dal monitor: il guadagno DDC non ha una scala standard e alcuni modelli lo applicano in modo poco lineare.

## Problemi comuni

**"nessun monitor DDC/CI" nel menu.** Vedi [Permessi su /dev/i2c](#permessi-su-devi2c). Se `ddcutil detect` mostra il monitor ma `ddcutil getvcp 16 18 1A` non restituisce valori, il monitor non espone i guadagni via DDC/CI.

**Il menu conta il monitor ma i colori non cambiano.** Il monitor è in un preset di fabbrica: passa alla modalità Utente/Custom dall'OSD.

**L'icona non compare.** L'area di notifica del desktop non supporta StatusNotifierItem. Lucerna continua a funzionare lo stesso; per chiuderla usa `pkill -x lucerna`, che ripristina i colori.

**Il monitor è rimasto caldo dopo un crash.** Avvia Lucerna e chiudila da Esci: i valori originali vengono riscritti dal file salvato.

**Messaggi di diagnostica.** Avvia l'AppImage da terminale: Lucerna scrive sullo standard error i monitor trovati, i guadagni originali e ogni errore DDC.

## Compilare

Servono Rust stabile, le intestazioni di libudev e squashfs-tools:

```sh
sudo dnf install systemd-devel squashfs-tools    # Fedora
cargo test
./appimage.sh
```

`appimage.sh` compila in release, scarica una volta il runtime ufficiale AppImage (type2-runtime) in `target/`, crea l'immagine squashfs e produce `Lucerna-<versione>-x86_64.AppImage` nella cartella del progetto. Non serve appimagetool.

### Struttura

| Percorso | Contenuto |
|---|---|
| `src/main.rs` | Tutto il programma: configurazione, calcolo della temperatura, DDC/CI, tray, test. |
| `assets/` | Icona e file .desktop dell'AppImage. |
| `appimage.sh` | Costruzione dell'AppImage. |

Dipendenze principali: [`ddc-hi`](https://crates.io/crates/ddc-hi) per DDC/CI, [`ksni`](https://crates.io/crates/ksni) per l'icona StatusNotifierItem, [`sunrise`](https://crates.io/crates/sunrise) per alba e tramonto, [`chrono`](https://crates.io/crates/chrono), [`serde`](https://crates.io/crates/serde) e [`toml`](https://crates.io/crates/toml) per orari e configurazione, [`ctrlc`](https://crates.io/crates/ctrlc) per i segnali di chiusura.
