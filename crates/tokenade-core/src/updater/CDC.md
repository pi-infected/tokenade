# Mise à jour automatique : le choix de l'utilisateur (domaine `updater`)

Tokenade peut se mettre à jour seul : une fois par jour il lit le manifeste signé de la dernière version publiée
et remplace son binaire. Ce domaine dit **qui décide** si ce remplacement a lieu, et quand la question se pose.
La vérification du manifeste (signature, empreinte, démarrage du nouveau binaire) est un autre contrat, supposé
tenu ici. Décision de l'utilisateur du 17/12 (élément delivery-os 405, issue GitHub #17) : « Demander à
l'installation ».

Acteurs : `user` (une personne qui lance une commande dans un terminal), `agent` (un agent de code qui lance
`tokenade install` sans terminal), `system` (la vérification quotidienne, lancée en arrière-plan).

1. **Trois états.** Le choix vaut `unset` (jamais répondu), `on` ou `off`. `off` est le fichier
   `auto-update-off` du dossier d'état de Tokenade, que les versions précédentes lisent déjà ; `on` est le fichier
   `auto-update-on`. Les deux ne coexistent jamais.
2. **La question à l'installation.** `tokenade install` lancé par `user`, choix `unset` et sans option de mise à
   jour, pose une fois la question « Keep Tokenade up to date automatically? [Y/n] ». Une réponse vide ou oui donne
   `on` ; non donne `off`. Choix déjà `on` ou `off` : aucune question.
3. **Les options.** `tokenade install --auto-update` donne `on`, `--no-auto-update` donne `off`, sans question, quel
   que soit l'acteur. Les deux ensemble : refus, code de sortie 2, rien ne change.
4. **Sans personne devant l'écran.** `tokenade install` lancé par `agent` sans option ne pose pas de question et ne
   change pas le choix. Choix `unset` : la mise à jour reste active, et l'installation affiche une ligne qui dit
   comment la couper (`tokenade upgrade --off`).
5. **Changer d'avis.** `tokenade upgrade --on` donne `on`, `tokenade upgrade --off` donne `off`, par `user` ou
   `agent`.
6. **La vérification quotidienne.** `system` n'installe une nouvelle version que si le choix n'est pas `off` et que
   la variable `TOKENADE_NO_AUTO_UPDATE` n'est pas posée. Sinon il ne fait rien.

Propriétés :
- aucune mise à jour automatique n'est installée pendant que le choix vaut `off` ou que la variable est posée
  (règle 6) ;
- la question n'est jamais posée deux fois : une fois posée, le choix n'est plus `unset` (règle 2).
