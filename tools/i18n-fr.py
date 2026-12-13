# The French dictionary: every English string slot draws, then its French (EXACT), and the
# strings with a name or number in them (TEMPLATES). Run: python3 tools/i18n-fr.py, which
# writes crates/slot-ui/src/i18n_fr.rs.
EXACT = r'''
Up|Haut
Down|Bas
Left|Gauche
Right|Droite
A Button|Bouton A
B Button|Bouton B
L Button|Bouton L
R Button|Bouton R
Select Button|Bouton Select
Start Button|Bouton Start
Turbo A|Turbo A
Turbo B|Turbo B
Save State|Sauvegarder l'état
Load State|Charger l'état
Screenshot|Capture d'écran
Brightness Up|Luminosité +
Brightness Down|Luminosité −
Blue Light Down|Lumière bleue −
Blue Light Up|Lumière bleue +
Palette Back|Palette précédente
Palette Next|Palette suivante
Shader Next|Filtre suivant
Shader Back|Filtre précédent
FF Toggle|Avance rapide (bascule)
Sunlight Up|Plein soleil +
Sunlight Down|Plein soleil −
Reset Game|Redémarrer le jeu
Guide|Guide
Previous Shelf|Étagère précédente
Next Shelf|Étagère suivante
Favorite|Favori
Remove Recent|Retirer des récents
Previous|Précédent
Next|Suivant
Collections|Collections
1 min|1 min
12-Hour|12 h
24-Hour|24 h
About|À propos
Accept Self-Signed|Accepter auto-signé
Add|Ajouter
Add to which collection?|Ajouter à quelle collection ?
Added|Ajoutées
All|Tout
All Done|Terminé
All Games|Tous les jeux
An update is available|Une mise à jour est disponible
Apply|Appliquer
Applying Labels|Application des étiquettes
Australia|Australie
Authenticating|Authentification
Auto-Join|Connexion auto
Autodetect|Détection auto
Automatic|Automatique
Back|Retour
BaseOS did not see the update|BaseOS n'a pas vu la mise à jour
BaseOS refused the update|BaseOS a refusé la mise à jour
Battery Display|Affichage batterie
Battery is low|Batterie faible
Bezel|Cadre
Bezels|Cadres
Blue Light|Lumière bleue
Both|Les deux
Brazil|Brésil
Brightness|Luminosité
Caching New Labels|Mise en cache des étiquettes
Can't reach|Injoignable
Can't write to SD card|Écriture impossible sur la carte SD
Cancel|Annuler
Cancelled|Annulé
Card is full|Carte pleine
Card repair failed|Échec de la réparation
Change|Changer
Charge the battery to repair|Chargez la batterie pour réparer
Check Wi-Fi in the System menu.|Vérifiez le Wi-Fi dans le menu Système.
Check for Updates|Mises à jour
Check logs|Voir les journaux
Check the network has internet access.|Vérifiez l'accès internet du réseau.
Checking for updates|Recherche de mises à jour
Choose|Choisir
City|Ville
Classic|Classique
Clear|Effacer
Clock|Horloge
Clock Not Set|Horloge non réglée
Close|Fermer
Color Correction|Correction couleur
Connect|Connecter
Connected|Connecté
Connecting|Connexion
Connecting to Wi-Fi|Connexion au Wi-Fi
Contrast|Contraste
Controls|Commandes
Correction Off|Correction désactivée
Correction On|Correction activée
Could Not Connect|Connexion impossible
Could not connect|Connexion impossible
Could not check for updates|Vérification impossible
Could not fetch update info|Infos de mise à jour indisponibles
Could not join Wi-Fi|Connexion Wi-Fi impossible
Could not save the game|Sauvegarde du jeu impossible
Crisp|Brut
Cursor|Curseur
Custom|Perso
Custom Label|Étiquette perso
Custom Shell|Coque perso
Dark|Sombre
Date & Time|Date et heure
Delete|Supprimer
Delete this save state?|Supprimer cette sauvegarde d'état ?
Delete this screenshot?|Supprimer cette capture ?
Disconnect|Déconnecter
Done|OK
Dot|Point
Download failed|Échec du téléchargement
Download kept failing|Le téléchargement échoue sans cesse
Drop|Poser
End Link|Terminer la liaison
Enter Password|Mot de passe
Enter a server first|Indiquez d'abord un serveur
Every button goes back to its default.|Chaque bouton reprend sa valeur par défaut.
Every shelf key goes back to its default.|Chaque touche d'étagère reprend sa valeur par défaut.
Every shortcut goes back to its default.|Chaque raccourci reprend sa valeur par défaut.
Existing|Existant
Finished|Terminé
Mark as Finished (Hold X)|Marquer comme terminé (X maintenu)
Cheats|Cheats
Cheat on|Cheat activé
Cheat off|Cheat désactivé
Cheats Added|Cheats ajoutés
Finished Games|Jeux terminés
Exit Game|Quitter le jeu
Expired|Expiré
Fast Forward|Avance rapide
Fast Forward Sound|Son en avance rapide
Favorites|Favoris
Fetch Box Art|Récupérer les jaquettes
Fetch Missing Art|Récupérer les images
Fetching Art|Récupération des images
Fetching Box Art|Récupération des jaquettes
Filter: CRT|Filtre : CRT
Filter: Crisp|Filtre : Brut
Filter: LCD 1x|Filtre : LCD 1x
Filter: LCD PSP|Filtre : LCD PSP
Filter: Scanlines|Filtre : Lignes
Filter: Sharp|Filtre : Net
Filter: Smooth|Filtre : Lisse
Finish|Finition
Fit|Format d'origine
Forget|Oublier
Frame Blending|Fusion d'images
Free some space, then try again.|Libérez de l'espace, puis réessayez.
Full Screen|Plein écran
Game Reset|Jeu réinitialisé
Game Titles|Titres des jeux
Game is gone from the server|Le jeu n'est plus sur le serveur
Gamebit failed|Échec de Gamebit
Gamebit has stopped.|Gamebit s'est arrêté.
Gameplay|Jeu
GBC only|GBC uniquement
General|Général
Germany|Allemagne
Getting IP|Obtention de l'IP
Ghosting|Rémanence
Glitter|Paillettes
Grid|Grille
Guide Help|Aide du guide
Handwritten|Manuscrite
Help|Aide
Hide|Masquer
Home|Accueil
Host|Hôte
IP Address|Adresse IP
Icon|Icône
In-Game|En jeu
Install|Installer
Installs off on server|Installations désactivées sur le serveur
Integer|Entier
Invalid Password|Mot de passe invalide
Invalid Port|Port invalide
It cannot be brought back.|Elle ne pourra pas être récupérée.
Italy|Italie
Japan|Japon
Join|Rejoindre
Join a Wi-Fi network first.|Connectez-vous d'abord à un réseau Wi-Fi.
Keep|Garder
Keyboard Help|Aide du clavier
Kid Mode|Mode enfant
Kid Mode is off until restart|Mode enfant désactivé jusqu'au redémarrage
Kid Shelf|Étagère enfant
Label Color|Couleur d'étiquette
Label Hex|Hex étiquette
Label Printer|Étiquette
Language|Langue
Leave it empty for an open network|Laissez vide pour un réseau ouvert
Left Stick as D-Pad|Stick gauche en croix
Lid|Capot
Lid Power Off|Arrêt au rabat
Light|Clair
Link|Liaison
Link ended|Liaison terminée
Linked|Lié
Load|Charger
Logo Only|Logo seul
Lost the connection|Connexion perdue
Mix|Mélange
Move|Déplacer
Multi-file ROMs are not supported|ROM multi-fichiers non prises en charge
NO WI-FI|PAS DE WI-FI
Name already exists, use a different name|Ce nom existe déjà, choisissez-en un autre
Name not allowed, use a different name|Nom non autorisé, choisissez-en un autre
Netherlands|Pays-Bas
Network|Réseau
Network Name|Nom du réseau
Network forgotten|Réseau oublié
New Collection|Nouvelle collection
Nickname|Surnom
No Art Found|Aucune image
No Connection|Pas de connexion
No IP Address|Pas d'adresse IP
No New Labels|Aucune nouvelle étiquette
No Other Labels|Aucune autre étiquette
No link support|Liaison non prise en charge
No one joined, try again|Personne n'a rejoint, réessayez
None|Aucun
Not Connected|Non connecté
Not connected|Non connecté
Not Set|Non réglé
Not enough space on the card|Espace insuffisant sur la carte
Not now|Plus tard
Notched|Encoche
Nothing was changed. Try again later.|Rien n'a changé. Réessayez plus tard.
Number of frames|Nombre d'images
Off|Non
On|Oui
One Shelf|Une étagère
Open|Ouvrir
Or enter|Ou saisir
Other Network|Autre réseau
Overlay|Superposition
Overlays|Superpositions
Pair|Associer
Paired|Associé
Pairing|Association
Pairing lacks permissions|Association non autorisée
Password|Mot de passe
Percentage|Pourcentage
Pick|Choisir
Picture: 4:3|Image : 4:3
Picture: Fill|Image : plein écran
Finished!|Terminé !
Not finished|Pas terminé
Player 1|Joueur 1
Please switch to gpSP|Passez à gpSP
Please switch to mGBA|Passez à mGBA
Plug in before updating BaseOS. A installs anyway.|Branchez avant de mettre à jour BaseOS. A installe quand même.
Powering Down|Extinction
Press SELECT + START to repair|SELECT + START pour réparer
Progress is not being saved|La progression n'est pas sauvegardée
Protocol|Protocole
Range|Portée
Real Label|Vraie étiquette
Recents|Récents
Recording|Enregistrement
Remove|Retirer
Repair|Réparer
Repair the SD card?|Réparer la carte SD ?
Repairing SD Card|Réparation de la carte SD
Reset|Réinitialiser
Reset All|Tout réinitialiser
Reset all controls?|Réinitialiser toutes les commandes ?
Reset all shelf keys?|Réinitialiser les touches d'étagère ?
Reset all shortcuts?|Réinitialiser tous les raccourcis ?
Restart|Redémarrer
Restarting|Redémarrage
Resume|Reprendre
Resume on Insert|Reprise à l'insertion
Resume on Power On|Reprise à l'allumage
Retry|Réessayer
Rewind|Retour arrière
Rounded|Arrondi
Rumble|Vibration
SCAN OR GO TO|SCANNEZ OU ALLEZ SUR
SD Card|Carte SD
SD card repaired|Carte SD réparée
SP Screen|Écran SP
Scale|Échelle
Scan|Scanner
Scan for Networks|Rechercher des réseaux
Scan with|Scannez avec
Scandinavia|Scandinavie
Scanlines|Lignes
Scanning for networks|Recherche de réseaux
Screen|Écran
Screenshot Captured|Capture enregistrée
Screenshot Failed|Échec de la capture
Screenshots|Captures
Scroll|Défiler
Select|Sélectionner
SELECT|SELECT
START|START
Server|Serveur
Set|Régler
Set Automatically|Régler automatiquement
Set Server before pairing.|Réglez le serveur avant d'associer.
Set the clock|Réglez l'horloge
Set the date and time, then try again.|Réglez la date et l'heure, puis réessayez.
Settings|Réglages
Settings and editing lock.|Verrouille réglages et édition.
Shader|Filtre
Shader: Dot|Filtre : Point
Shader: Grid|Filtre : Grille
Shader: LCD|Filtre : LCD
Shader: Off|Filtre : aucun
Shader: Shimmerless|Filtre : Shimmerless
Shader: Simpletex|Filtre : Simpletex
Shape|Forme
Sharp|Net
Shelf|Étagère
Shelf Mode|Mode étagère
Shelves|Étagères
Shell Color|Couleur de coque
Shell Hex|Hex coque
Shift|Maj
Shortcuts|Raccourcis
Show|Afficher
Skip|Passer
Smooth|Lisse
Solid|Uni
Space|Espace
Spain|Espagne
State Loaded|État chargé
State Saved|État sauvegardé
States|États
Status|État
Start|Lancer
Stop|Arrêter
Stopped|Arrêté
Stopping|Arrêt
Stretch|Étirer
Supports single button and MENU+button.|Un bouton seul ou MENU + bouton.
Supports single button and two button chords.|Un bouton seul ou deux boutons ensemble.
Swap|Échanger
Sweden|Suède
System|Système
The cable came loose|Le câble s'est débranché
The download was damaged|Le téléchargement est corrompu
The radio did not come up|La radio ne s'est pas allumée
The update could not be read|Mise à jour illisible
Theme|Thème
Pixel Mode|Mode pixel
Boot Screen|Écran de démarrage
Original|Original
They cannot be brought back.|Elles ne pourront pas être récupérées.
This device has no Wi-Fi|Cet appareil n'a pas de Wi-Fi
Tick|Cocher
Time|Heure
To unlock, hold START, SELECT, L2 and R2|Pour déverrouiller, maintenez START, SELECT, L2 et R2
Tools|Outils
Try again later.|Réessayez plus tard.
Turn On|Activer
Turn on Kid Mode?|Activer le mode enfant ?
Turn on Wi-Fi to see networks|Activez le Wi-Fi pour voir les réseaux
Undo Load|Annuler chargement
Undo Reset|Annuler la réinit.
Undo Save|Annuler sauvegarde
Unselect|Désélectionner
Unsupported file type|Type de fichier non pris en charge
Updates are available|Des mises à jour sont disponibles
View|Voir
WILL APPLY|S'APPLIQUERA
Waiting|En attente
Waiting for a friend|En attente d'un ami
Wallpaper|Fond d'écran
Wallpaper Tint|Teinte du fond
Wallpaper Tint: 25%|Teinte du fond : 25%
Wallpaper Tint: 45%|Teinte du fond : 45%
Wallpaper Tint: 65%|Teinte du fond : 65%
Wallpaper Tint: Off|Teinte du fond : aucune
Wallpapers|Fonds d'écran
Wi-Fi Lost|Wi-Fi perdu
Wi-Fi Off|Wi-Fi désactivé
World|Monde
Wrap|Boucler
Write|Écrire
Wrong Password|Mot de passe incorrect
Your friend unplugged|Votre ami s'est déconnecté
Your phone|Votre téléphone
Zip could not be read|Zip illisible
Zip holds more than one ROM|Le zip contient plusieurs ROM
Zip holds no playable ROM|Le zip ne contient aucune ROM jouable
Zoom Out|Dézoomer
just now|à l'instant
or later needed|ou plus récent requis
Floppy is up to date|Floppy est à jour
slot only plays GB, GBC and GBA|Format non pris en charge
Floppy restarts when it is done.|Floppy redémarre une fois terminé.
Game Boy grey|Game Boy gris
Game Boy black|Game Boy noir
Game Boy Color clear|Game Boy Color transparent
Boktai clear|Boktai transparent
Disc|Disque
Replace All Art|Remplacer les images
1 cart will be redone|1 image sera remplacée
1 cart has no art|1 jeu sans image
the server|le serveur
was denied|a été refusée
expired|a expiré
while turning on.|pendant l'allumage.
Pan|Déplacer
Multi|Plusieurs
Drill Dozer red|Drill Dozer rouge
Yoshi green|Yoshi vert
Made in Wario white|Made in Wario blanc
Kirby pink|Kirby rose
Pinball yellow|Pinball jaune
Advance charcoal|Advance anthracite
Advance Video grey|Advance Video gris
WarioWare smoke|WarioWare fumé
BIOS does not match|BIOS différent
SNES Core|Cœur SNES
Sync|Synchro
Linked Consoles|Consoles liées
Sync Now|Synchroniser
Link a Console|Lier une console
Enter a Code|Entrer un code
Unlink This Console|Délier cette console
Console linked|Console liée
Wrong code|Code incorrect
No console found|Aucune console trouvée
Synced|Synchronisé
Already in sync|Déjà synchronisé
Sync failed|Synchro impossible
Console unlinked|Console déliée
Syncing|En cours
Failed|Échec
Never|Jamais
Just Now|À l'instant
Code|Code
'''
TEMPLATES = r'''
{}+UP|{}+HAUT
{}+DOWN|{}+BAS
{}+LEFT|{}+GAUCHE
{}+RIGHT|{}+DROITE
{n} carts will be redone|{n} images seront remplacées
{n} carts have no art|{n} jeux sans image
{n} of {n}|{n} sur {n}
{n}/{n} finished|{n}/{n} terminés
{} was forgotten|{} oublié
{} wants to play|{} veut jouer
{} is the latest version.|{} est la dernière version.
{n} hr ago|il y a {n} h
{n} min ago|il y a {n} min
{n} selected|{n} sélectionnées
Added {} to {}|{} ajoutés à {}
Added to {}|Ajouté à {}
Add {}|Ajouter {}
Delete {} screenshots?|Supprimer {} captures ?
Forget {}?|Oublier {} ?
Move {}|Déplacer {}
Remove last game from {}?|Retirer le dernier jeu de {} ?
Remove from {}?|Retirer de {} ?
Removed from {}|Retiré de {}
RomM refused the request ({})|RomM a refusé la requête ({})
Same as Console {}|Comme la console {}
Same as {}|Comme {}
{} WANTS TO PLAY|{} VEUT JOUER
Floppy on {}|Floppy sur {}
{} Min Ago|Il y a {} min
{} H Ago|Il y a {} h
{} D Ago|Il y a {} j
{} Consoles|{} consoles
'''
def pairs(t): return [tuple(l.split('|',1)) for l in t.strip().split('\n')]
ex=pairs(EXACT); te=pairs(TEMPLATES)
keys={k for k,_ in ex}
assert len(keys)==len(ex), [k for k in keys if [a for a,_ in ex].count(k)>1]
for k,v in ex:
    if v in keys and v!=k: print('COLLISION',k,'->',v)
def rs(s): return s.replace('\\','\\\\').replace('"','\\"')
out=['// Generated: the French for every English string slot draws. Keys are the English as the code',
     '// writes it; `{}` in a template stands for a name the code puts in.','',
     'pub(crate) const EXACT: &[(&str, &str)] = &[']
out+=[f'    ("{rs(k)}", "{rs(v)}"),' for k,v in ex]
out+=['];','','pub(crate) const TEMPLATES: &[(&str, &str)] = &[']
out+=[f'    ("{rs(k)}", "{rs(v)}"),' for k,v in te]
out+=['];','']
open(__import__('pathlib').Path(__file__).resolve().parent.parent/'crates/slot-ui/src/i18n_fr.rs','w').write('\n'.join(out))
print(len(ex),len(te))
