# Labo : déboguer Floppy en direct sur la console

Pour une session (Claude Code ou toi) lancée sur un PC du même Wi-Fi que la console.

## 1. Ouvrir l'accès SSH (une fois)

1. La console doit être en **v2.1.1 ou plus** (*Réglages > Système > Mises à jour*).
2. Sur le PC, crée une clé réservée au labo :
   `ssh-keygen -t ed25519 -f ~/.ssh/slot_lab -N ""`
3. Mets le contenu de `~/.ssh/slot_lab.pub` dans `Config/ssh/authorized_keys` sur la carte, de l'une de ces deux façons :
   - par le serveur de la console (*Réglages > Réseau > Serveur*, ouvrir l'adresse affichée dans un navigateur, taper le code PIN) ;
   - en mettant la carte SD dans le PC.
4. Redémarre la console (ou lance un jeu puis reviens : `launch_frontend.sh` relance le serveur SSH à chaque démarrage de slot).
5. Connecte-toi : `ssh -p 2222 -i ~/.ssh/slot_lab root@<IP de la console>`. Pour l'IP, prends l'adresse affichée par *Réglages > Réseau > Serveur*, ou celle de la console dans la liste des appareils de ta box.

Le serveur SSH est Dropbear (`System/dev/dropbearmulti`), sur le port **2222** : le port 22 est pris par le SSH de BaseOS lui-même (mot de passe `root` tant que `ssh_password` n'est pas réglé dans `baseos.conf` ; à changer). Le nôtre accepte uniquement les clés, jamais les mots de passe (`-s`). Son journal est `Logs/ssh.log`. Pour le couper, supprime `Config/ssh/authorized_keys`.

Copier un fichier vers la console (la console n'a ni sftp ni scp côté serveur) :
`ssh -p 2222 -i ~/.ssh/slot_lab root@IP "cat > /mnt/sdcard/chemin" < fichier`

## 2. Où regarder

| Quoi | Où, sur la console |
|---|---|
| Carte SD | `/mnt/sdcard` |
| Journal de slot | `/mnt/sdcard/Logs/slot.log` (et `slot.log.1` pour le lancement précédent) |
| Démarrages, mises à jour, passage à PPSSPP | `/mnt/sdcard/Logs/slot-session.log` |
| Sortie de PPSSPP | `/mnt/sdcard/Logs/external.log` |
| Lanceur | `/mnt/sdcard/System/launch_frontend.sh` |
| Passage d'un jeu PSP à PPSSPP | `/mnt/sdcard/System/external/psp.sh` (note laissée par slot dans `/run/slot-external`) |
| PPSSPP autonome | `/mnt/sdcard/System/PPSSPP/` (`PPSSPPSDL`, `lib/`, `assets-1.20.4/` ; l'ancien `assets/` est celui de la v1.19.3, hérité) |
| Réglages et sauvegardes PPSSPP | `/mnt/sdcard/Saves/PSP/` (`SYSTEM/ppsspp.ini`, `SYSTEM/controls.ini`, `SAVEDATA/`, `PPSSPP_STATE/`). Le PPSSPP de Floppy lit et écrit tout sous `$XDG_CONFIG_HOME/ppsspp/PSP` (jamais `/mnt/vendor`) : `psp.sh` en fait un lien vers `Saves/PSP` (`XDG_CONFIG_HOME=/run/slot-ppsspp`, le FAT n'ayant pas de liens), y verse ce que le PPSSPP d'Anbernic a laissé sous `/mnt/vendor/deep/ppsspp/PSP` (une fois par carte : marqueur `Saves/PSP/SYSTEM/vendor-merged`, à supprimer pour refaire la fusion ; copié et laissé en place si la mémoire de la console est en lecture seule ; une carte passée sur une autre console ne reprend pas les sauvegardes Anbernic de celle-ci), y copie une fois les réglages livrés dans `System/PPSSPP/PSP/SYSTEM`, et y déplace ce qu'un ancien PPSSPP a laissé dans `System/PPSSPP/PSP` |
| PPSSPP marqué en panne (slot rejoue alors la PSP sur son cœur) | `/mnt/sdcard/System/PPSSPP/broken` |

Suivre PPSSPP en direct : lance le jeu PSP depuis l'étagère, puis
`tail -f /mnt/sdcard/Logs/external.log`

slot coupe le Wi-Fi dès qu'un jeu entre dans la fente. Quand le SSH est activé
(`Config/ssh/authorized_keys`), `psp.sh` le rallume pendant que PPSSPP tourne : compte une
quinzaine de secondes après le lancement avant que la console réponde de nouveau.

## Piloter la console à distance

- **Boutons :** écrire des `input_event` (24 octets) dans `/dev/input/event1` (`ANBERNIC-keys`) les injecte comme de vrais appuis, pour slot comme pour PPSSPP. Codes : A `0x130`, B `0x131`, Y `0x132`, X `0x133`, L1 `0x134`, R1 `0x135`, SELECT `0x136`, START `0x137`, MENU `0x138` ; croix : `EV_ABS` `ABS_HAT0X`/`ABS_HAT0Y` (±1). Insérer une cartouche : maintenir A 0,8 s.
- **Écran :** `/dev/fb0` (720x960, 32 bits BGRA, `stride` 2880) ; la moitié affichée est donnée par `/sys/class/graphics/fb0/pan` (`0,0` ou `0,480`). Marche aussi sous PPSSPP.
- **Volume :** `KEY_VOLUMEUP` (115) et `KEY_VOLUMEDOWN` (114) passent aussi par `ANBERNIC-keys`. Vol+ et Vol- ensemble coupent le son (`muted=1` dans `Config/slot.state`) ; un appui sur l'une des deux le rend.
- **Gestes de slot :** MENU bref ouvre le menu ; MENU maintenu 1 s éjecte la cartouche. Sur l'étagère, A (même bref) insère : ne jamais envoyer A sans avoir vu l'écran. SELECT puis R1/L1 dans les 600 ms : sauver/charger un état. Une page qui s'ouvre avale les appuis de sa courte animation : attendre 0,5 s avant de naviguer.
- **Sans Wi-Fi :** une cartouche en place coupe le Wi-Fi, donc le SSH. Pour tester un jeu, copier `tools/lab/press.sh` et `tools/lab/qa.sh` dans `/tmp` et lancer `setsid nohup /tmp/qa.sh NOM "hold:a:0.8 wait:10" "menu wait:1.5" "b hold:menu:1.4 wait:5" &` : le script appuie, garde l'écran et l'état du son dans `/tmp/qa`, éjecte ; le Wi-Fi revient sur l'étagère (une vingtaine de secondes) et on récupère `/tmp/qa`. `press.sh` sait aussi `hold:NOM:SECONDES`, `wait:SECONDES` et `chord:select:r1`.
- **Son :** slot libère la carte dès que le jeu se tait (`audio released after silence`) ; un écran titre muet laisse donc `closed`. Pendant la musique, `/proc/asound/card0/pcm0p/sub0/status` est `RUNNING` et `hw_ptr` avance de 48000 par seconde.
- **Tests sur la console :** `tools/lab/console-tests.sh in_game_menu quick_menu` (ou `lib` pour les tests unitaires de slot, `-p slot-ui board toast` pour un autre crate) compile les tests pour la console, les y copie et les lance détachés : ceux du crate `slot` pilotent le matériel et coupent le Wi-Fi. À la fin, le script relance slot (ce qui quitte un jeu resté ouvert et rallume le Wi-Fi), attend la console, affiche les résultats et efface `Cache/t`. `the_game_does_not_draw_during_the_insert` y échouait.
- **États :** `States/<CONSOLE>/<cœur>/<jeu>/` (`resume.state` à l'éjection, `AAAA-MM-JJ_HH-MM-SS.state` et sa vignette pour SELECT+R1).

## 3. Problèmes ouverts

- ~~PPSSPP se bloque à la boîte « sauvegarder sur le Memory Stick ? »~~ Réglé : PPSSPP ne recevait aucun bouton. BaseOS n'avait pas `udevd` avant la 1.6.0, et la SDL d'Anbernic prenait les boutons de la console pour un clavier. `psp.sh` écrit les entrées `/run/udev/data` qu'`udevd` aurait faites. MENU ouvre le menu de PPSSPP, dont « Quitter » ramène à slot (`PauseMenuExitsEmulator`).
- **UMD :** depuis la v2.1.1, l'UMD doit entrer dans la fente avant que PPSSPP prenne le relais. Dans `slot.log`, la ligne `slot: psp: handing … to PPSSPP` doit venir après l'animation.

## 4. Construire et publier

Le code est sur https://github.com/Mikasway/floppy. Le binaire `slot` pour la console se construit sous Linux (voir *Développement* dans le README et `tools/make-release.sh`). Pour essayer un binaire sans publier de version, remplace `/mnt/sdcard/System/slot`, puis redémarre l'appli.
