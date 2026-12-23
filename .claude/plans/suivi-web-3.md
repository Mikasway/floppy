# suivi-web-3 — préexistants relevés pendant suivi-web-2 (page de l'accès web)

Base : console-build ffd316db. Branche : claude/suivi-web-3-9b2f. Lot dispatché par l'orchestrateur.

## Tâches
- [x] 1. Fiche d'un jeu : suit le jeu renommé, sinon retour à la liste. Garde `rom=` côté serveur (games.rs, `asked_for`) : écriture sans `rom=` → 400, autre jeu à cette place → 409 ; lecture vérifiée quand `rom=` est là. La page l'envoie toujours ; un 409 ramène à la liste avec un message, sans réessai.
- [x] 2. files.rs : dossier illisible → 500 « card unavailable », plus une liste vide.
- [x] 3. ResourceTab : dossier figé au début de la suppression.
- [x] 4. Bouton retour nommé, cibles de 44 px sur téléphone (app.css), noms de fichiers entiers à 390 px.
- [x] Tests rouges avant (41 web, 7 Rust), verts après ; captures et mesures dans art-work/suivi-web-3/.
- [ ] Relectures, PR vers console-build, CI verte, worker_done.

## Décisions
- 2026-12-23 orchestrateur (ask) : garde serveur faite dans ce lot, un seul point de contrôle dans games.rs.
- 2026-12-23 la garde propre à la suppression laissait passer une suppression simple sans `rom=` ; remplacée par le point de contrôle unique.
- 2026-12-23 place au-delà de la liste avec `rom=` : même 409 (le dernier jeu de la liste a disparu).
- 2026-12-23 lecture récursive : un sous-dossier illisible refuse le tout, une liste partielle passerait pour complète.
- 2026-12-23 GamesTab et GuideViewer envoient aussi `rom=`.
- 2026-12-23 image de cartouche : `rom=` ajouté à son adresse ; un refus laisse l'image vide, sans quitter la page.
- 2026-12-23 cibles de 44 px : une règle unique dans app.css plutôt que bouton par bouton. Exception : lien « Libretro » dans une phrase.
- 2026-12-23 ecc-typescript-reviewer : 5 points corrigés, tests à l'appui. Le principal : une réponse demandée sous l'ancien nom (miniature d'état) ramenait à la liste après un renommage réussi. L'envoi multiple de cadres avait le même défaut que la suppression : dossier figé aussi.
- 2026-12-23 round 1 (4faca0ee) : sécurité PASS (3 mineurs, 1 [PR] : exception de l'image en cache écrite en commentaire) ; reviewer FAIL (3 majeurs, 3 mineurs) ; design FAIL (1 majeur, 2 mineurs). Tous les [PR] corrigés : renommage envoyé une seule fois, message de recherche d'étiquette toujours clos, menu Actions aligné, ancien nom oublié hors de la fiche, test de dossier illisible sauté sous root, champs et tableau à 44 px, sauvegardes et guides sur deux lignes, « console » partout en anglais.
- 2026-12-23 [PRÉEXISTANT base], à arbitrer : BrowseView relit le dossier ouvert à chaque fichier d'un envoi multiple et après la confirmation d'une suppression (même défaut que le point 3) ; un envoi de sauvegarde vérifie le jeu au début, pas à l'écriture finale ; `carts()` rend une liste vide si Games/<console> est illisible ; vidage des corps refusés sans borne de durée ; panneau « Déplacer » ouvert hors écran à 390 px et débordant avec un nom long ; Modal sans role dialog ni piège de focus.
