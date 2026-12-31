# Mode d’emploi de PtitBrunBackup

## Sauvegarder

1. Fermez Word, Outlook et vos autres applications : un fichier ouvert risque de ne pas être copié.
2. Ouvrez PtitBrunBackup et branchez un disque de sauvegarde. Son nom s’affiche au bout de quelques
   secondes.
3. Cliquez sur **Sauvegarder**. Au bout de quelques minutes, la fenêtre montre ce qui va être copié.
4. Cliquez sur **Lancer la sauvegarde**. Vous pouvez alors vous éloigner, mais laissez le disque
   branché : le PC ne se mettra pas en veille tout seul.
5. Lisez le résultat :

- **Vos fichiers sont à l’abri** : tout est sauvegardé. Éjectez le disque avant de le débrancher.
- **Déjà à jour** : rien n’avait changé depuis la dernière sauvegarde. Éjectez aussi le disque.
- **Presque tout est à l’abri** : cliquez sur **Voir la liste** pour savoir ce qui n’a pas été copié
  et quoi faire, puis sur **Sauvegarder à nouveau**.
- **Autre message** : la sauvegarde n’est pas complète. La phrase sous le titre dit quoi faire. Vos
  fichiers, eux, sont toujours sur le PC.

Pour arrêter une sauvegarde en cours, cliquez sur **Interrompre**. Elle sera incomplète : refaites-la
dès que possible.

## Si une question s’affiche

L’application demande votre accord quand **beaucoup de fichiers ont changé** ou qu’un **dossier est
maintenant vide**. Si cela ne vient pas de vous, choisissez **Ne pas sauvegarder** et demandez de
l’aide : votre sauvegarde précédente reste intacte.

## Changer de disque

1. Éjectez et débranchez le premier disque (voir plus bas), puis branchez le second.
2. Attendez que son nom s’affiche, puis cliquez sur **Sauvegarder** et
   **Lancer la sauvegarde**.

Quand aucun disque n’est branché, la fenêtre indique l’ancienneté de la sauvegarde de chacun. Rangez
l’un des deux loin du PC et évitez de les brancher en même temps : un accident n’en toucherait alors
qu’un seul.

## Récupérer un fichier

1. Branchez un disque de sauvegarde, ouvrez-le dans l’Explorateur, puis ouvrez le dossier
   `PtitBrunBackup`.
2. Pour la dernière version, ouvrez le dossier où se trouvait le fichier, par exemple `Documents`.
3. Pour un fichier supprimé ou une version plus ancienne, ouvrez `_Archive`, puis le dossier de la
   bonne date. Chacun contient les fichiers remplacés ou supprimés par la sauvegarde de ce jour-là.
4. Copiez le fichier sur le PC. Ne le déplacez pas et ne travaillez pas directement sur le disque.

Les anciennes versions sont conservées 180 jours.

## Débrancher un disque

1. Attendez la fin de la sauvegarde.
2. Cliquez sur l’icône *Retirer le périphérique en toute sécurité*, près de l’horloge, puis sur
   *Éjecter*.
3. Débranchez le disque quand Windows vous y invite.

## Mettre à jour l’application

Quand une nouvelle version existe, **Mettre à jour** s’affiche en haut de la fenêtre. Cliquez dessus
quand vous avez une minute : l’application télécharge la nouvelle version, puis se ferme et se rouvre
toute seule. Vos réglages et vos sauvegardes ne changent pas. Pour renoncer pendant le
téléchargement, cliquez sur **Interrompre**.

Si la mise à jour n’a pas pu se faire, vous pouvez sauvegarder comme d’habitude et réessayer un autre
jour.

Si le courant est coupé à cet instant précis et que l’application ne s’ouvre plus, regardez dans son
dossier : si `ptitbrun-backup.old.exe` s’y trouve, renommez-le en `ptitbrun-backup.exe`, ou demandez
de l’aide.

## Modifier les réglages

Cliquez sur **Réglages** pour choisir les dossiers, les disques et la langue. Un disque doit être
branché pour être ajouté. Retirer un dossier ou un disque de la liste ne supprime jamais ce qui est
déjà sauvegardé. Le numéro de version, utile pour demander de l’aide, est tout en bas.
