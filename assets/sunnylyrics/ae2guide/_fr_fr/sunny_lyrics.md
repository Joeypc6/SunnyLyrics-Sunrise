# Sunny Lyrics

Sunny Lyrics affiche les paroles du titre que tu écoutes, ligne par ligne en rythme avec la musique : sur ton ATH et
flottant dans le monde autour de toi.

## Pour commencer

Lance un titre dans Spotify, un navigateur web ou n'importe quel lecteur qui apparaît dans les commandes multimédia de
ton système. Sunny Lyrics le trouve tout seul. Aucune connexion n'est nécessaire.

- **Windows :** fonctionne avec tout ce qui figure dans le panneau multimédia (la fenêtre du volume).
- **Kopuz :** Sunny Lyrics dialogue directement avec Kopuz et utilise ses propres paroles (mot par mot quand il les a),
  sous Windows, Linux et macOS.
- **Linux :** nécessite la commande `playerctl`.
- **macOS :** Spotify et Apple Music sont détectés. La première fois, macOS demande si Minecraft peut les contrôler ;
  autorisez-le (Réglages Système > Confidentialité et sécurité > Automatisation). Les autres lecteurs ne sont pas
  détectés sous macOS.

Si plusieurs applis jouent en même temps, **Appli musicale** (onglet Synchro) choisit celle à suivre : Spotify, Kopuz ou ton navigateur. Seul son morceau s'affiche alors, et rien tant qu'elle ne joue pas. **Détecter** (par défaut) suit le morceau que ton système indique comme actuel.

## D'où viennent les paroles

1. **Les paroles de Kopuz,** quand le titre joue dans Kopuz.
2. **Tes propres fichiers.** Place des fichiers `.lrc` (synchronisés) ou `.txt` (bruts) dans
   `config/sunnylyrics/lyrics/`, nommés `Artist - Title.lrc` ou `Title.lrc`. Les tiens passent toujours en premier.
3. **LRCLIB.** Sinon, le titre est cherché sur lrclib.net, une base de paroles publique et gratuite. Seuls le titre,
   l'artiste, l'album et la durée sont envoyés.

Le mod ne fournit aucune parole et ne garde celles trouvées qu'en mémoire jusqu'à ce que tu quittes.

## Styles

Choisis un rendu avec **Style** sur la page Paramètres (onglet Affichage) :

- **Scène** : chaque ligne apparaît quelque part dans le monde autour de toi (au-dessus d'un animal ou d'un
  joueur proche, ou juste devant), lettre par lettre dans sa propre couleur lumineuse, avec des étincelles ; puis elle
  s'efface et la suivante surgit ailleurs. **Couleurs de scène** choisit une couleur neuve par ligne, ta couleur
  d'accent ou les couleurs de l'album. Avec **Afficher les
  paroles** sur Sur l'ATH ou Les deux, les paroles s'affichent aussi sur l'ATH, avec tous ses réglages.
- **Éclatant** : les mots s'illuminent en couleurs ensoleillées fluides quand ils sont chantés, avec une lueur douce,
  une légère vague et le mot actuel qui rebondit. Dans le monde, les mots se balancent et dérivent, et des notes
  montent autour d'eux.
- **Arc-en-ciel** : chaque lettre a sa couleur, qui balaie la ligne.
- **Couleurs de l'album** : couleurs tirées de la pochette du titre (Windows).
- **Classique** (par défaut) : couleurs unies, sans mouvement. Le plus léger pour les FPS : les autres styles et les paroles dans le monde dessinent plus de texte à chaque image.

**Police** (onglet Affichage) règle la police des paroles, sur le HUD et dans le monde : celle du jeu, Néon, Néon cursive, Arcade, Terminal, Pixel, Enseigne, Rétro, Manuscrite, Marqueur ou Spatial ; **Gras** l'épaissit. L'aperçu en bas de la page des réglages montre tes paroles telles qu'elles apparaîtront. Les deux chats du panneau changent à chaque ouverture (**Chats : Chats au hasard**), ou choisis-les avec **Choisir mes chats**.

L'onglet **Styles** propose des looks tout prêts (Épuré, Néon, MUSIQUE, Vague arc-en-ciel, Karaoké, Coucher de soleil, RÉTRO, Minuit, Rêveur, AFFICHE) : un clic règle style, police et couleurs d'un coup ; chaque tuile s'affiche dans son look.

### Où vont les lignes

**Placement** (onglet Monde, ou le bouton Placement du panneau `;`) choisit où vont les lignes dans le monde, une ligne
à la fois :

- **Devant** (par défaut) : chaque ligne à environ 15 blocs devant toi, tour à tour à droite et à gauche, un peu
  au-dessus des yeux, tournée vers toi. Elle reste en place quand tu marches ; au-delà de 7 blocs par seconde elle te
  suit (complètement dès 20), et les nouvelles lignes vont plus loin et plus grandes. **Distance** et **Hauteur** la
  déplacent.
- **Ciel** : chaque ligne en hauteur sur un cercle de 20 blocs autour de toi et 14 de haut, devant, à droite puis à
  gauche, penchée vers toi.

Les lignes se voient à travers les murs (**Visible à travers les murs**, activé par défaut). **Couleurs des paroles** (onglet Affichage, pour Classique, et pour Scène avec ta couleur de surlignage) : **De l'environnement** (par défaut) teinte les paroles selon ce qui t'entoure, sur le HUD et dans le monde : ardentes près d'un feu ou de lave, violettes dans une forêt biscornue ou près d'endermen, vertes près de zombies ou dans la verdure ; là où rien n'a de couleur, elles gardent ta couleur de surlignage. **Couleurs fixes** utilise les couleurs de texte et de surlignage que tu choisis. Les réglages qui ne changent rien avec tes autres choix sont masqués. **Placement : HUD** les
affiche plutôt à l'écran.

## Dispositions de l'ATH

Dans l'onglet ATH de la page Paramètres, **Disposition ATH** change la place des paroles à l'écran (Scène les affiche
plutôt dans le monde) :

- **Ruban** : les lignes sur un fond doux.
- **Carte** : une carte de verre sombre avec le titre, ses couleurs, un petit égaliseur, les lignes et une barre de
  progression. Elle reste quand un titre n'a pas de paroles.
- **Compact** : une ligne sur une barre fine avec un trait de progression.
- **Flottant** : les lignes sans fond.

**Lignes affichées** règle 1, 3 ou 5 lignes. Pendant un titre, une carte avec sa pochette, son nom, l'artiste et la durée reste en haut à gauche (onglet Affichage : **Carte du titre en cours** : En haut à droite, En haut à gauche ou Désactivé ; sans **Garder la carte affichée**, elle n'apparaît que 5 secondes au début d'un titre).

Pendant ton titre, la musique de Minecraft s'estompe et revient ensuite (**Baisser la musique du jeu**). Les paroles se
masquent 5 secondes après la pause ou l'arrêt de ta musique (**Masquer en pause**).

Titres venant d'un navigateur (YouTube et similaires) : le nom « Artist - Title (Official Video) » est découpé et
nettoyé, et une vidéo plus longue que le titre retrouve quand même ses paroles ; ajuste **Synchro des lignes** si la
vidéo a une intro. Sunny Lyrics ne peut pas lire les sous-titres d'une page web : aucun mod Minecraft ne voit dans ton
navigateur.

## Touches

- **'** (apostrophe) : afficher ou masquer les paroles.
- **;** : ouvrir le panneau des paroles.
- **Piste précédente**, **Lecture / pause**, **Piste suivante** : non liées tant que tu n'as pas choisi de touches.

Change-les dans Options > Contrôles > Sunny Lyrics.

## Le panneau des paroles

- **En lecture** : le titre, ton lecteur et la durée, avec **◀◀**, **−10 s**, **▶ ❚❚**, **+10 s** et **▶▶** pour ton
  lecteur de musique.
- **Synchro des lignes** : si les lignes arrivent trop tôt ou trop tard, appuie sur **−50 −10 +10 +50** (ms) pour ce
  titre ; **↺** réinitialise.
- **Synchro des mots** : si le remplissage mot à mot devance ou suit le chant, appuie sur les mêmes boutons. Celle-ci
  est conservée pour tous les titres (elle est aussi sur la page Paramètres).
- **Recharger**, **Vider le cache** et **Dossier paroles**.
- **Soirées…**, **Paramètres…**, **Masquer paroles** et **Terminé** en bas.

## Soirées d'écoute

Partage ce que tu écoutes avec tous ceux du serveur. Appuie sur **Soirées…** dans le panneau des paroles :

- La liste montre en direct chaque soirée du serveur : l'hôte, le titre et le nombre d'auditeurs.
- **Rejoindre** pour écouter avec eux, **Quitter** pour arrêter, **Terminer** la tienne, ou **Lancer ta soirée**.
  Plusieurs soirées peuvent coexister, une par hôte.
- **En tant qu'hôte**, tu choisis la musique : tape un titre dans **Changer de titre** et appuie sur Entrée (Kopuz, ou
  Spotify si tu écoutes Spotify et l'as connecté, lit le premier résultat), et utilise **◀◀ −10 s ▶ ❚❚ +10 s ▶▶**.
  Tout le monde suit ton lecteur.
- **Partager le contrôle** : sous tes commandes, chaque auditeur a **Co-hôte** (il peut aussi changer le titre, mettre en
  pause, passer et avancer ou reculer de 10 s sur ton lecteur) et **Nommer hôte** (cède la soirée ; tu y restes comme
  auditeur).
- **En tant que membre**, tu vois les paroles de l'hôte au même instant. **Lire sur** choisit comment tu entends le
  titre : **Désactivé** (paroles seules, lance-le toi-même), **Spotify** ou **Kopuz**. Sunny Lyrics n'envoie jamais de
  musique : c'est ton propre lecteur qui la joue.
- Une soirée se termine quand son hôte la termine ou quitte le serveur. Elle exige Sunny Lyrics sur le serveur (ou en
  solo, ouvert au LAN).

### Soirées dans Kopuz

Avec **Lire sur : Kopuz**, Sunny Lyrics trouve le titre de l'hôte dans Kopuz (kopuz.moe, un lecteur de musique gratuit),
le lance à la position de l'hôte, met en pause et reprend avec lui, et le recale s'il dérive. Garde simplement Kopuz
lancé ; il faut que le titre soit dans ta bibliothèque Kopuz ou l'une de ses sources.

### Soirées sur Spotify

Avec **Spotify Premium**, **Lire sur : Spotify** lance chaque titre sur **ton propre Spotify** à la position de l'hôte.
Il faut une application Spotify à toi (Spotify n'autorise cela que par ce biais) :

1. Connecte-toi sur developer.spotify.com, ouvre le Dashboard et crée une application.
2. Ajoute l'URI de redirection `http://127.0.0.1:43127/callback` et coche **Web API**.
3. Copie le **Client ID** de l'application.
4. Appuie sur **Configurer Spotify…** sur la page Soirées : cela ouvre `config/sunnylyrics/`. Colle l'identifiant dans
   `spotify.json` : `{"client_id": "your id"}`.
5. Appuie sur **Connecter Spotify** et connecte-toi dans le navigateur. Sunny Lyrics demande seulement de lire et de
   contrôler la lecture.

- Spotify doit être ouvert sur un appareil (ce PC ou ton téléphone).
- Si tu choisis toi-même un autre titre, la soirée ne pilote plus : appuie sur **Reprendre le titre** pour y revenir.
- Seul un jeton de connexion est conservé, dans `config/sunnylyrics/spotify-token.json`. **Déconnecter Spotify** le
  supprime.

## Paramètres

Chaque réglage est sur la page **Paramètres** : appuie sur **Paramètres…** dans le panneau des paroles, ou sur
**Config** pour Sunny Lyrics dans la liste des mods. Les couleurs ont **Choisir…** : glisse sur le carré et la barre de
teinte, clique un préréglage ou saisis un code hexa, puis **Utiliser**. Onglets :

- **Affichage** : où s'affichent les paroles, le style, les couleurs, l'ombre du texte, la carte du titre en cours, la
  musique du jeu et le masquage en pause.
- **ATH** : la disposition (Ruban, Carte, Compact, Flottant), les lignes affichées, la position, la taille, l'arrière-plan
  et les décalages.
- **Monde** : placement, distance, hauteur, taille du texte, lueur, étincelles.
- **Synchro** : synchro des lignes et des mots pour tous les titres, recherche en ligne, tes fichiers `.lrc`, paroles
  brutes.
- **Soirée** : quel lecteur joue les titres de la soirée.

Pointe un réglage pour voir son effet. **‹ ›** font avancer un nombre pas à pas, **« »** par pas de dix ; **Réinit.
l'onglet** remet l'onglet par défaut.
