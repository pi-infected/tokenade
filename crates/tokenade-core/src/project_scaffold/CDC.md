# Fichiers de règles des agents (domaine `project_scaffold`)

Tokenade écrit, dans le fichier de règles de chaque agent de code (`CLAUDE.md`, `AGENTS.md`, `.cursorrules`,
règles globales sous le dossier personnel…), un bloc qui apprend à l'agent ses commandes. Ce domaine dit ce que
Tokenade a le droit d'écrire, où, et ce qu'il retire. Il se prouve seul : il suppose que la détection des agents
(`detect`) et la lecture des choix d'installation (`install_state`) tiennent leurs propres contrats.

Acteurs : `user` (la personne qui lance `tokenade install` ou `tokenade uninstall`) et `hook` (la réparation
automatique lancée au début d'une session d'agent). Aucun autre acteur n'écrit ces fichiers.

1. **Bloc délimité.** Tout ce que Tokenade écrit dans un fichier de règles tient entre `SCAFFOLD_MARKER` et
   `SCAFFOLD_END_MARKER`, plus, dans un fichier qu'il crée, un en-tête (`WRAPPER_TITLE`, `WRAPPER_INTRO`). Le reste
   du fichier appartient à l'utilisateur : aucune action de Tokenade ne le modifie, ne le déplace ni ne l'efface.
2. **Installer.** `tokenade install` mémorise le périmètre choisi (`--only <agent>`, ou tous les agents) et écrit le
   bloc à la version courante (`SCAFFOLD_VERSION`) dans le fichier de chaque agent présent sur la machine et couvert
   par ce périmètre. Un fichier qui n'existait pas est créé avec l'en-tête. Un fichier hors périmètre n'est pas
   touché, même s'il porte un bloc d'une installation précédente.
3. **Un seul bloc, à jour.** Un fichier porte au plus un bloc. Écrire le bloc dans un fichier qui en porte déjà un
   (même d'une version plus ancienne) le remplace sur place.
4. **Pas de second exemplaire.** Un agent qui lit déjà le bloc dans un autre fichier (par exemple un agent qui lit
   aussi `AGENTS.md`) ne reçoit pas de bloc dans son propre fichier ; écrire pour lui retire le bloc qui s'y
   trouverait.
5. **Réparer.** Au début d'une session, la réparation automatique (`hook`) refait ce que ferait l'installation, avec
   le périmètre mémorisé, et rien d'autre. Elle ne fait rien quand Tokenade n'est pas installé.
6. **Désinstaller.** Seul `user` désinstalle. `tokenade uninstall` retire le bloc de tous les fichiers de règles, dans
   le périmètre ou non. Un fichier qui ne contient plus que l'en-tête de Tokenade est supprimé ; un fichier qui
   garde du contenu de l'utilisateur reste, sans bloc ni en-tête.
7. **Rien de vide.** Un fichier créé par Tokenade ne reste jamais sur le disque sans bloc ni contenu de
   l'utilisateur.

Propriétés :
- l'installation retirée, aucun fichier ne porte de bloc ni ne reste avec le seul en-tête (règles 6 et 7) ;
- un bloc n'est jamais d'une version plus récente que celle de Tokenade (règle 3) ;
- un agent qui lit le bloc ailleurs n'en porte pas dans son propre fichier (règle 4).
