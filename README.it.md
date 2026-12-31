# Tizzone

**Un agente da terminale per un solo modello locale: Mistral 5 Nano.** Scritto in Rust, circa 3.200 righe, tre dipendenze. Non raccoglie dati e parla solo con il tuo server, a meno che tu non accenda la rete o colleghi altri programmi.

*[Read it in English](README.md)*

![Tizzone corregge un difetto: ha eseguito i test, trovato la causa e chiede prima di modificare](docs/edit.png)

Gli agenti fatti per i modelli cloud mandano istruzioni lunghe, decine di strumenti, e si fidano del modello quando dice che ha finito. In locale ogni parola in più costa tempo, il ragionamento a volte non si ferma, e "ho finito" spesso non è vero. Tizzone fa il contrario: **al modello un compito piccolo e pulito per volta; memoria, controlli e decisione su cosa è finito li tiene il programma.**

## Cosa fa

- **Controlla il lavoro da solo.** Apre le pagine cambiate in un browser nascosto (errori, pagina vuota, niente che si muove, comandi che non rispondono, misura da telefono), controlla la sintassi ed esegue i tuoi test. Se non può controllare scrive *non verificato*, mai *fatto*.
- **Sale una scala solo quando serve.** Diretto → correzione con l'errore esatto → da capo con gli appunti → revisore indipendente in sola lettura → un compito alla volta. Ti avvisa quando sale e si ferma se non migliora.
- **`/goal`** lavora finché un giudice separato non dimostra che ogni condizione è raggiunta.
- **Chiede prima di scrivere o eseguire**, mostrando la modifica. Maiusc+Tab cambia tra chat, agente che chiede e agente libero.
- **I comandi girano isolati** ([bubblewrap](https://github.com/containers/bubblewrap)): vedono la cartella di lavoro e i programmi di sistema, non la tua cartella personale, e non hanno la rete finché non scrivi `/rete`.
- **`/annulla`** rimette i file com'erano prima dell'ultimo turno, senza toccare il tuo `.git`.
- **Lo guidi mentre lavora**: scrivi, e ti legge al passo successivo.
- **Velocità vere**, contate dal server, separate tra ragionamento e scrittura.
- **Note di mestiere**: 15 file brevi scelti dal programma, al massimo due per richiesta. Puoi aggiungere i tuoi.
- **MCP senza peso**: tutti i programmi passano da un solo strumento.
- Parla **italiano e inglese**, secondo la lingua del sistema.

## Installazione

Per ora solo Linux. Servono una versione recente di Rust, `git` e `bubblewrap`.

```bash
git clone https://github.com/Paxeel029/tizzone
cd tizzone
cargo install --path .
```

Facoltativi: Chromium o Google Chrome per provare le pagine, `wl-copy` per gli appunti, `python3` e `node` per controllare il codice.

Collegamento del modello, `config.json`, limiti e uso senza interfaccia sono spiegati nel [README in inglese](README.md#connect-the-model).

## Licenza

[Apache 2.0](LICENSE). Costruito con Claude Code.
