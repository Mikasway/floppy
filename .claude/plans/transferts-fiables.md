# Transferts web fiables (proposition 11)

Base : console-build c5ed3ecf. Plan validé par l'orchestrateur, GO du propriétaire.

## État des lieux (avant)
- **Réception** : la page envoie un fichier par requête `POST /api/<ressource>/<dossier>` en multipart (`web/src/api/client.ts`, `uploadFiles`). `server/files.rs` (`post`, `upload`) lit le corps par blocs de 64 Ko.
- **Écriture** : dans `<nom>.part`, à côté du fichier final, puis `sync_all` et renommage. Un `.part` n'est pas une extension de jeu, donc il n'est jamais listé comme jeu.
- **Validation** : PIN, noms refusés par la carte, chemin gardé sous la racine (`paths.rs`). La taille n'est contrôlée que par la fin du multipart.
- **Wi-Fi coupé ou navigateur fermé** : le serveur abandonne tout de suite, ou après 30 s de silence, et efface le `.part`. Tout est à renvoyer. La page dit seulement « ROM upload failed ».
- **Carte pleine** : découverte en cours d'écriture, erreur 500 sans explication. L'espace libre est calculé par `/api/fs` mais jamais montré.
- **Console éteinte pendant l'envoi** : le `.part` reste sur la carte, rien ne le nettoie.

## Réalisé
- [x] `server/transfer.rs` : envoi brut dans `Cache/uploads`, repris à l'octet déjà reçu, taille vérifiée, renommé à la fin.
- [x] `server/space.rs` : espace utilisable, réserve de 16 Mio, refus 507 avant l'envoi.
- [x] Restes effacés au démarrage du serveur, à son arrêt et au démarrage de la console.
- [x] Page web : espace libre affiché, lot trop gros refusé avant le premier octet, reprise automatique, erreurs claires.
- [x] Tests serveur et page, captures avant/après.
- [x] Relectures, PR.

## Décisions
- 2026-12-22 Reprise par position (`offset`) en une seule requête, pas par morceaux : le serveur garde déjà ce qu'il a reçu. Si c'est faux : ajouter un découpage côté page, le serveur l'accepterait presque tel quel.
- 2026-12-22 Reprise limitée à une session du serveur : le PIN change à chaque ouverture, et après une coupure de courant la fin d'un fichier partiel n'est pas sûre. Coût : tout renvoyer dans ce cas.
- 2026-12-22 Temporaires dans `Cache/uploads` : ce dossier n'est qu'à nous, le nettoyage ne peut donc pas toucher un fichier de l'utilisateur. Les anciens `.part` déjà présents ne sont pas effacés, car rien ne prouve qu'ils viennent de Floppy.
- 2026-12-22 Le multipart reste accepté (scripts, ancienne page en cache) et passe par le même dossier.
- 2026-12-22 Relectures, 2 rounds. Round 1 : 3 majeurs et des mineurs, tous corrigés. Round 2 : 2 mineurs (`listVolumes` silencieux pour l'explorateur, réservation multipart) corrigés et testés, sans nouvelle relecture.

## Suivi, hors lot (préexistant)
- PIN à 4 chiffres sans limite d'essais (`http.rs`, `authorized`) : 10 000 essais possibles depuis le même Wi-Fi.
- Envois de la fiche de jeu (`Body::save_to`) : encore un `.part` à côté du fichier, sans nettoyage après une coupure de courant.
- `server_files::case_only_rename_works` échoue sous Windows (`same_inode` n'y existe pas).
- À mesurer sur console : durée d'écriture finale et de suppression d'un temporaire de plusieurs Go.
