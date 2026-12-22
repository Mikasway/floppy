# Accès web : essais du PIN limités, envois de la fiche de jeu fiables

Base : console-build 4b39ef5a. Suite de la PR 44. Plan validé par l'orchestrateur, GO du propriétaire.

## État des lieux (avant)
- **PIN vérifié à un seul endroit** : `server/http.rs`, `handle` → `authorized`, avant tout appel au routeur, pour tout chemin dont le premier segment décodé est `api`. Aucun compteur, comparaison `==`. Le PIN change à chaque ouverture de Gamebit (`session.rs`, `bring_up`).
- **Routes sans PIN** : `GET /api/auth` (répond seulement qu'un PIN est requis) et les fichiers de la page (`static_page`, lecture seule, enfermée dans `System/web`). **Aucune route ne lit ou n'écrit la carte sans PIN.**
- **Écritures qui passent par `transfer.rs`** : `POST /api/fs`, `/api/roms`, `/api/art`, `/api/saves`, `/api/guides`, etc. (brut et multipart).
- **Écritures qui n'y passent pas** :
  - `POST /api/games/<tag>/<id>/saves` et `/guides` : `Body::save_to`, un `<nom>.part` à côté du fichier, jamais nettoyé après une coupure. Une requête sans taille annoncée remplaçait la sauvegarde par un fichier vide.
  - `POST /api/games/<tag>/<id>/art` : `atomic_write`, temporaire à côté de l'étiquette, même défaut.
  - Hors envoi, donc hors lot : images de cartouches (`carts.rs`, dans `Cache/`), étiquette cherchée en ligne (`fetch-label`), renommages, dossiers.

## Réalisation
- [x] `server/gate.rs` : essais limités, comparaison en temps constant, réponse 429.
- [ ] Page : message « trop d'essais » et quoi faire. **Sorti du lot** : le garde-fou refuse toute installation, la page ne peut être ni construite ni testée ici. Le serveur répond 429 `too many wrong PINs`.
- [x] `transfer::receive_whole` : sauvegardes, guides et étiquettes de la fiche de jeu ; `Body::save_to` retiré.
- [x] Tests rouges avant, verts après, dont les 10 000 codes.
- [x] Relectures (2 tours), PR 47, CI verte.

## Décisions
- 2026-12-22 Blocage jusqu'à la réouverture de Gamebit : 10 codes faux différents pour tous les appareils ensemble, 5 pour un seul. Plus simple et plus sûr qu'un délai croissant : au plus 10 chances sur 10 000 par ouverture, sans horloge, et changer de connexion ou d'adresse n'aide pas. Un délai laisserait les essais continuer pendant que le propriétaire attend.
- 2026-12-22 Le même code faux répété ne compte qu'une fois : un onglet resté ouvert avec l'ancien PIN envoie des dizaines de requêtes et n'apprend rien à personne.
- 2026-12-22 Un appareil entré avec le bon PIN le reste quand les autres sont bloqués, jusqu'à ses propres 5 codes faux. Coût : au plus 5 essais de plus par appareil déjà entré.
- 2026-12-22 Reste possible : quelqu'un qui prend plusieurs adresses sur le Wi-Fi peut provoquer le blocage exprès. Les appareils déjà entrés continuent, les autres attendent la réouverture. Aucune donnée n'est touchée.
- 2026-12-22 Les envois de la fiche de jeu peuvent utiliser les 16 Mio que les gros envois laissent libres : cette place est là pour les sauvegardes.
- 2026-12-22 Relectures, round 1 : 2 majeurs (réserve appliquée aux sauvegardes, vieil onglet qui enferme le propriétaire dehors) et des mineurs, corrigés.
- 2026-12-22 Les envois de la fiche de jeu ne se reprennent pas : sauvegardes, guides et étiquettes sont petits. Seuls le dossier temporaire, la place, la taille et le nettoyage sont communs avec la PR 44.
- 2026-12-22 Mesuré avant correctif : les 10 000 codes passent en 20 s et l'un d'eux supprime une sauvegarde.

## Suivi, hors lot
- Page : message de blocage et captures (écrit mais ni construit ni testé : `art-work/acces-web/page-non-testee.patch`).
- Préexistant, lu dans le code et non reproduit : `createFolder`, `moveFile` et `deleteFile` de `web/src/api/client.ts` ignorent un refus ; un `.sav` de 0 octet remplace la sauvegarde ; un inconnu peut occuper les 8 connexions en envoyant un octet de temps en temps.
- Relecture, round 2 : sécurité PASS ; code FAIL sur un seul point, à arbitrer. Sans la partie page, un appareil bloqué (5 codes faux) voit ses chiffres s'effacer sans explication. À livrer dans la même version que ce lot.
