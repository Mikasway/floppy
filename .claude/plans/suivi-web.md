# suivi-web — suite des PR 49 et 51 (page de l'accès web)

Base : console-build bdc48d53. Branche : claude/suivi-web-7c3e. Plan validé par le propriétaire (GO), lot dispatché par l'orchestrateur.

## Tâches
- [x] 1. Refus muets : moveFile, createFolder, deleteFile lèvent `ConsoleRefusal` (web/src/api/refusal.ts) ; BrowseView, ResourceTab, BiosSlot, BootLogoView affichent la raison traduite (uploadErrorText). Téléchargement de la liste : échec affiché aussi.
- [x] 2. Carte pleine : `formatRoom` écrit « 0 o » ; tuile « libres sur » jamais trouée (masquée si la taille de la carte est inconnue).
- [x] 3. Lien ?pin= : `loginStart` (web/src/lib/loginStart.ts) ; le PIN de l'adresse est prérempli, envoyé seulement au clic sur « Se connecter » ; le PIN gardé par l'appareil passe d'abord.
- [x] 4. Phrases du serveur : test consoleSays.spec.ts lit crates/slot/src/server/*.rs et échoue si une phrase n'est ni traduite ni classée.
- [ ] Captures 1280/768/390 (fr) + 390 (en), mesures.txt, relues.
- [ ] ecc-typescript-reviewer, puis reviewer + security-reviewer + design-reviewer (2 rounds max).
- [ ] PR vers console-build, CI verte, worker_done.

## Décisions
- 2026-12-22 pas de code stable dans les réponses du serveur (`{"error": "<phrase>"}` + statut) : test de lecture des sources Rust, protocole inchangé — si faux : une phrase construite autrement que par Refused::new / Reply::error / bad() échappe au test (le test compte les appels et échoue s'il ne sait pas en lire un).
- 2026-12-22 QR : le code de la console (server/mod.rs:101) produit `http://<ip>/?pin=<pin>` ; rien ne distingue un scan d'un lien forgé, donc un geste (un clic sur « Se connecter », bouton déjà sous le doigt, focus dessus) — si faux : un clic de trop sur le parcours QR.
- 2026-12-22 PIN gardé essayé avant celui du lien : un lien forgé ne déconnecte plus un appareil déjà admis — coût : un essai (sur 5) quand le PIN gardé est périmé, déjà le cas sans lien.
- 2026-12-22 « delete failed », « move failed », « mkdir failed » : aucune raison affichée (la page dit déjà l'échec).
- 2026-12-22 aucun Rust touché.
- 2026-12-22 round 1 (ts-reviewer, reviewer FAIL 1 majeur, sécurité FAIL 2 mineurs, design FAIL) corrigé : raison inconnue = jamais d'anglais brut (l'échec seul) ; « busy » traduit ; mots de la console séparés de l'anglais affiché (SAID) ; refus de liste amené à l'écran ; Renommer/Déplacer en ErrorNote ; pas de focus sur « Se connecter » ; PIN gardé non effacé si la console n'a pas répondu ; PIN du lien proposé seulement si le PIN gardé est absent ou refusé ; `error=` ignoré quand un PIN est proposé.
- 2026-12-22 non prouvé / hors lot (préexistants) : listFiles refusé affiché « Aucun fichier » (BrowseView load, FileManagerView) ; pas de X-Frame-Options côté serveur ; redirect=/?x laisse une page vide ; renameGame sans raison ; cases du PIN sans nom accessible.
- 2026-12-22 round 2 : sécurité PASS (1 mineur corrigé : PIN gardé mis de côté sans l'oublier quand la console n'a pas répondu) ; reviewer : 2 mineurs (décision « proposer le PIN du lien » sortie en fonction pure testée, même PIN que le gardé refusé non reproposé ; adresse nettoyée avant de savoir si le lien sera proposé : laissé, choix de produit) ; design FAIL sur un point (bandeau de refus sous l'en-tête collant) corrigé par `scroll-mt-28`, mesuré par moi (0 px recouvert à 390/768/1280), PAS relu par le design-reviewer (2 rounds atteints).
