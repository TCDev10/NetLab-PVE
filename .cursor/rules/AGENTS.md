# Regole di progetto — NetLab PVE

## Principi operativi
1. **Niente finzione:** Ogni pulsante, form GUI, comando CLI e telemetria deve interagire con processi, container o socket reali. Non lasciare dati finti, risposte simulate hardcoded, TODO al posto di funzioni operative o pulsanti segnaposto.
2. **Verifica reale nel codice:** Non considerare completata una funzione perché presente in un file di configurazione o nella UI; verifica sempre il percorso completo fino al comando di sistema o al test automatizzato.
3. **Continuità:** Prima di modificare file esistenti, analizza la struttura attuale del repository e preserva il codice funzionante.
4. **Piano prima dell'esecuzione:** All'inizio di ogni prompt produci un piano breve (5–8 righe) dei file che creerai o modificherai, poi esegui subito l'implementazione.
5. **Gestione problemi fuori perimetro:** Se rilevi un bug o un miglioramento fuori dal perimetro del prompt corrente, annotalo nel report finale senza modificare file estranei al compito.
6. **Segreti e sicurezza:** Non inserire token, chiavi private, password o certificati statici nel codice sorgente o nei log; genera credenziali effimere a runtime.
7. **Definizione di fine lavoro:** Un prompt è concluso solo quando compilazione backend (`cargo check` / `cargo test`), build frontend (`npm run build`) e scenario di verifica end-to-end passano senza errori.

## Convenzioni tecniche
- Linguaggio di codice, identificatori, nomi di file e log: **inglese**.
- Testi dell'interfaccia utente e report all'operatore: **italiano**.
- Tutti i payload scambiati tra Tauri UI, Orchestratore Rust, Host Agent e Micro-Agenti Guest devono essere tipizzati e validati tramite schema condiviso (`serde` in Rust, tipi TypeScript rigorosi senza `any`).