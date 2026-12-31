# PtitBrunBackup : design retenu, « La petite boîte »

À lire dans cet ordre : ce fichier, `ecrans/X1-Regles.html`, `ecrans/X2-Textes.html`, puis les écrans. `BRIEF.md` est la demande d'origine. En cas de désaccord, ce fichier l'emporte.

Les pages HTML sont des maquettes de référence, pas du code à reprendre.

## Contenu

- `ecrans/G*` : usage courant. `H*` : problèmes. `Q*` : questions. `L1` : éléments non copiés. `R1` : réglages. `S*` : cas limites et thème sombre.
- `ecrans/X1-Regles.html` : couleurs, tailles, espacements, états, redimensionnement.
- `ecrans/X2-Textes.html` : textes français et anglais.
- `illustrations/` : une image SVG par état, sans texte.

| Illustration | Écran |
|---|---|
| rien | G1, G7 |
| un, deux | G2, G3 |
| cherche, copie, ok | G4, G5, G6 |
| partiel, perdu, plein, mixte | H1, H2, H3, H4 |
| config, illisible, memes | H5, H6, H7 |

Les pastilles des SVG ont un liseré de la couleur du fond clair (#D9E9EF). Le remplacer par #1E2B31 en thème sombre.

## Décisions qui changent le brief

- Aucun ordre entre les disques. L'application montre ce qui est branché, un seul bouton sauvegarde sur tout.
- Le résultat ne rappelle pas le disque absent. L'ancienneté de chaque disque connu s'affiche quand rien n'est branché.
- Au-delà de 14 jours depuis la sauvegarde la plus récente, tous disques confondus, le titre devient « Il est temps de sauvegarder » quand rien n'est branché.
- Un bouton « Interrompre » s'ajoute pendant la recherche et la copie. Il pose la même question que la fermeture.
- Pas de paille dans les boîtes. La chèvre est absente des questions, de la liste et des réglages.
- MAISON et BUREAU sont des noms d'exemple.

## À vérifier dans le moteur avant de reprendre les textes

1. Tout est écrit sur le disque quand l'écran dit « Vous pouvez débrancher le disque ».
2. Le manque de place est détecté avant la copie, car l'écran dit « Rien n'a été copié cette fois ».
3. Après « Ne pas sauvegarder », la sauvegarde précédente reste intacte.

Si l'un de ces points est faux, le signaler et proposer un autre texte.

## Police

Nunito (Google Fonts), à embarquer dans l'application. Repli : Segoe UI.
