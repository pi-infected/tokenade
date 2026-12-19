# Fichiers de règles des agents (domaine `project_scaffold`)

Tokenade écrit, dans le fichier de règles de chaque agent de code (`CLAUDE.md`, `AGENTS.md`, `.cursorrules`,
règles globales sous le dossier personnel…), un bloc qui apprend à l'agent ses commandes. Ce domaine dit ce que
Tokenade a le droit d'écrire, où, et ce qu'il retire. Il se prouve seul : il suppose que la détection des agents
(`detect`) et la lecture des choix d'installation (`install_state`) tiennent leurs propres contrats.

Acteurs : `user` (la personne qui lance `tokenade install` ou `tokenade uninstall`), `agent` (l'agent de code à qui
elle l'a demandé, une commande ne les distingue pas) et `system` (la réparation automatique). Aucun autre acteur
n'écrit ces fichiers.

La spec suit les fichiers globaux, un par agent, sous le dossier personnel. L'en-tête de la règle 1 n'existe que dans
les fichiers d'un projet : il est vérifié par les tests du code, pas par la spec.

1. **Bloc délimité.** Tout ce que Tokenade écrit dans un fichier de règles tient entre `SCAFFOLD_MARKER` et
   `SCAFFOLD_END_MARKER`, plus, dans un fichier qu'il crée, un en-tête (`WRAPPER_TITLE`, `WRAPPER_INTRO`). Le reste
   du fichier appartient à l'utilisateur : aucune action de Tokenade ne le modifie, ne le déplace ni ne l'efface.
2. **Installer.** Rien n'est écrit avant (décision 510). `tokenade install` mémorise le périmètre choisi (`--only <agent>`, ou tous les agents) et écrit le
   bloc à la version courante (`SCAFFOLD_VERSION`) dans le fichier de chaque agent présent sur la machine et couvert
   par ce périmètre. Un fichier qui n'existait pas est créé avec l'en-tête. Un fichier hors périmètre n'est pas
   touché, même s'il porte un bloc d'une installation précédente. Sans `--only`, l'installation garde le périmètre
   mémorisé ; `--defaults` l'oublie. Une installation refusée (agent inconnu ou absent) ne change rien et ne compte
   pas comme une installation.
3. **Un seul bloc, à jour.** Un fichier porte au plus un bloc. Écrire le bloc dans un fichier qui en porte déjà un
   (même d'une version plus ancienne) le remplace sur place.
4. **Pas de second exemplaire.** Un agent qui lit déjà le bloc dans un autre fichier (par exemple un agent qui lit
   aussi `AGENTS.md`) ne reçoit pas de bloc dans son propre fichier ; écrire pour lui retire le bloc qui s'y
   trouverait. Grok lit aussi le fichier de Claude Code : s'il est seul dans le périmètre et que ce fichier ne porte
   pas de bloc, il reçoit le bloc dans le sien. OpenCode et Kilo Code font exception : créer leur fichier masquerait
   le `CLAUDE.md` de l'utilisateur, le bloc va donc dans celui-ci.
5. **Réparer.** Au début d'une session, et à chaque commande sauf `install` et `uninstall`, la réparation automatique
   (`system`) refait ce que ferait l'installation, avec
   le périmètre mémorisé, et rien d'autre. Elle ne fait rien quand Tokenade n'est pas installé.
6. **Désinstaller.** Jamais automatique. `tokenade uninstall` retire le bloc de tous les fichiers de règles, dans
   le périmètre ou non. Un fichier qui ne contient plus que l'en-tête de Tokenade est supprimé ; un fichier qui
   garde du contenu de l'utilisateur reste, sans bloc ni en-tête.
7. **Rien de vide.** Un fichier créé par Tokenade ne reste jamais sur le disque sans bloc ni contenu de
   l'utilisateur.

Propriétés :
- l'installation retirée, aucun fichier ne porte de bloc ni ne reste vide (règles 6 et 7) ;
- un agent couvert qui lit le bloc ailleurs n'en porte pas dans son propre fichier (règle 4).
