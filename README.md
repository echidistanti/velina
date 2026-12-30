# Velina

Un lettore di PDF e fumetti che fa solo il lettore. Rust e [GPUI](https://www.gpui.rs), per Linux.

## A che punto è

In sviluppo. Oggi apre un PDF (anche protetto da password), lo scorre in continuo, lo ingrandisce e ricorda dove
l'hai lasciato. La password non viene mai salvata.

Cerca nel testo, seleziona e copia. Mostra due pagine affiancate, con o senza la copertina da sola, e una colonna con le
miniature o con l'indice del PDF.

Apre i fumetti in CBZ e CBR una pagina alla volta, senza leggere tutto il file. Un CBR compresso in modo "solido" viene
estratto mentre leggi in una cartella temporanea, cancellata alla chiusura.

Il menu "⋯" ha tutti i comandi, i file recenti, la luce della pagina (normale, seppia, notte) e la dimensione dei testi
della finestra. Alt+← torna dove eri prima di un salto.

Compila i moduli PDF direttamente sulla pagina: Tab passa da un campo all'altro, Spazio segna le caselle e apre gli
elenchi. "Salva con nome" (Ctrl+Maiusc+S) scrive una copia, l'originale non viene mai toccato. Non esegue JavaScript: i
totali e i formati più comuni funzionano, i calcoli scritti a mano dall'autore no. I moduli che solo Adobe Reader sa
aprire (XFA dinamici) non si possono compilare. Quello che scrivi in un campo password non finisce nella copia.

Ruota tutto il documento di un quarto di giro per volta (Ctrl+R a destra, Ctrl+Maiusc+R a sinistra) e se ne ricorda. "Salva
con nome" scrive una copia ruotata; i fumetti ruotano solo a schermo.

I link portano alla nota, alla pagina o al sito, che si apre nel browser: fermandoti sopra vedi dove vanno, e Alt+← torna
indietro. Quelli che aprirebbero un file del computer o un programma non fanno niente.

Da fare: ricarica automatica, "Apri con…".

## Tasti

Ctrl+O apre, Pag↑/Pag↓ e Spazio sfogliano, Home/Fine vanno all'inizio e alla fine, F11 schermo intero, un secondo F11 la sola pagina (per presentazioni; Esc esce), Ctrl+Q esce. Ctrl+più e Ctrl+meno (o Ctrl+rotella) ingrandiscono e
rimpiccioliscono, Ctrl+0 torna al 100%, Ctrl+1 adatta alla larghezza, Ctrl+2 alla pagina intera,
Ctrl+3 affianca due pagine e Ctrl+4 lascia da sola la copertina. F9 apre la colonna con miniature e indice.
F5 avvia la presentazione, Ctrl+5 cambia la luce della pagina, Alt+← e Alt+→ vanno indietro e avanti tra i salti.
Ctrl+F cerca (Invio e Maiusc+Invio, o F3, per i risultati), Ctrl+C copia, doppio clic seleziona la
parola e triplo la riga, Esc chiude la ricerca.

## Licenza

MIT o Apache-2.0, a scelta. Il disegno delle pagine viene da [PdfCraft](https://github.com/storytold/pdfcraft): vedi `NOTICE`.
