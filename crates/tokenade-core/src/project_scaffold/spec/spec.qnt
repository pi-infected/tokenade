// -*- mode: Bluespec; -*-
// Spec des fichiers de règles des agents (CDC.md). Elle fait autorité : le code la raffine.
// Contrat local : la détection des agents (`present`) et le périmètre mémorisé (`only`) sont supposés justes.
module spec {
  type Actor = { id: str, role: str }
  // header : l'en-tête que Tokenade pose dans un fichier qu'il crée ; block : version du bloc, 0 sans bloc ;
  // user : le fichier porte du contenu de l'utilisateur ; userSeen : ce que l'utilisateur y a écrit en dernier.
  type RuleFile = { exists: bool, header: bool, block: int, user: bool, userSeen: bool }
  type State = { files: int -> RuleFile, installed: bool, only: int, present: Set[int], current: int }
  type Params = { only: int }

  pure val ID_LIST = [1, 2, 3]
  pure val IDS = Set(1, 2, 3)
  // Agent de chaque fichier : 1 lit le fichier 1, 2 le fichier 2, 3 lit le fichier 3 et aussi un autre fichier.
  pure val AGENT_OF = Map(1 -> 1, 2 -> 2, 3 -> 3)
  pure val AGENTS = Set(1, 2, 3)
  pure val AGENT_LIST = [1, 2, 3]
  pure val READ_ELSEWHERE = Set(3)
  // 0 : tous les agents ; sinon l'agent de `--only`.
  pure val ONLY_CHOICES = Set(0, 1, 2, 3)
  pure val ACTORS = Set({ id: "ana", role: "user" }, { id: "session", role: "hook" })
  pure val SYSTEM = { id: "system", role: "system" }
  pure val PARAMS = Set(0, 1, 2, 3, 4).map(o => { only: o })
  pure val BOUND = 3
  pure val NO_FILE: RuleFile = { exists: false, header: false, block: 0, user: false, userSeen: false }
  pure val INIT: State = {
    files: Map(1 -> NO_FILE, 2 -> NO_FILE, 3 -> NO_FILE),
    installed: false, only: 0, present: Set(1, 2), current: 1
  }

  pure def f(s: State, i: int): RuleFile = s.files.get(i)
  pure def inScope(s: State, i: int): bool = s.only == 0 or s.only == AGENT_OF.get(i)
  pure def isPresent(s: State, i: int): bool = s.present.contains(AGENT_OF.get(i))

  // 1 et 6 : retirer le bloc et l'en-tête ; le fichier disparaît s'il ne garde rien de l'utilisateur.
  pure def strip(r: RuleFile): RuleFile =
    if (r.block == 0 and not(r.header)) r
    else r.with("block", 0).with("header", false).with("exists", r.exists and r.user)

  // 2, 3 et 4 : écrire le bloc courant, ou le retirer chez un agent qui le lit ailleurs.
  pure def ensureFile(s: State, i: int): RuleFile =
    if (READ_ELSEWHERE.contains(i)) strip(f(s, i))
    else f(s, i).with("header", f(s, i).header or not(f(s, i).exists)).with("exists", true).with("block", s.current)

  pure def ensureAll(s: State): State =
    s.with("files", s.files.keys().mapBy(i => if (inScope(s, i) and isPresent(s, i)) ensureFile(s, i) else f(s, i)))

  // 2. Installer
  pure def can_scaffold_install(s: State, a: Actor, p: Params): bool = a.role == "user"
  pure def pre_scaffold_install(s: State, p: Params): bool = ONLY_CHOICES.contains(p.only)
  pure def post_scaffold_install(s: State, a: Actor, p: Params): State =
    if (not(pre_scaffold_install(s, p))) s
    else ensureAll(s.with("installed", true).with("only", p.only))
  pure def ret_scaffold_install(s0: State, s1: State, a: Actor, p: Params): int =
    if (pre_scaffold_install(s0, p)) 0 else 2

  // 5. Réparer
  pure def can_scaffold_repair(s: State, a: Actor, p: Params): bool = a.role == "hook"
  pure def pre_scaffold_repair(s: State, p: Params): bool = s.installed
  pure def post_scaffold_repair(s: State, a: Actor, p: Params): State =
    if (not(s.installed)) s else ensureAll(s)

  // 6. Désinstaller
  pure def can_scaffold_uninstall(s: State, a: Actor, p: Params): bool = a.role == "user"
  pure def pre_scaffold_uninstall(s: State, p: Params): bool = s.installed
  pure def post_scaffold_uninstall(s: State, a: Actor, p: Params): State =
    if (not(s.installed)) s
    else s.with("installed", false).with("files", s.files.keys().mapBy(i => strip(f(s, i))))
  pure def ret_scaffold_uninstall(s0: State, s1: State, a: Actor, p: Params): int =
    if (pre_scaffold_uninstall(s0, p)) 0 else 2

  // L'utilisateur écrit dans un fichier qui n'a pas encore de contenu à lui (le plus petit).
  pure def firstWithoutUser(s: State): int =
    ID_LIST.foldl(0, (acc, i) => if (acc == 0 and not(f(s, i).user)) i else acc)
  pure def env_userWrites_pre(s: State): bool = firstWithoutUser(s) != 0
  pure def env_userWrites_post(s: State): State =
    s.with("files", s.files.set(firstWithoutUser(s),
      f(s, firstWithoutUser(s)).with("user", true).with("userSeen", true).with("exists", true)))

  // Un agent s'installe sur la machine (le plus petit absent).
  pure def firstAbsent(s: State): int =
    AGENT_LIST.foldl(0, (acc, g) => if (acc == 0 and not(s.present.contains(g))) g else acc)
  pure def env_agentAppears_pre(s: State): bool = firstAbsent(s) != 0
  pure def env_agentAppears_post(s: State): State = s.with("present", s.present.union(Set(firstAbsent(s))))

  // Une nouvelle version de Tokenade arrive.
  pure def env_release_pre(s: State): bool = s.current < BOUND
  pure def env_release_post(s: State): State = s.with("current", s.current + 1)

  // 1. Le contenu de l'utilisateur n'est changé par aucune action de Tokenade.
  pure def inv_user_kept(s: State): bool = IDS.forall(i => f(s, i).user == f(s, i).userSeen)
  // 7. Rien de vide.
  pure def inv_no_bare_header(s: State): bool =
    IDS.forall(i => (f(s, i).exists and f(s, i).header and not(f(s, i).user)) implies f(s, i).block > 0)
  // 6. Désinstallé, plus aucun bloc ni en-tête.
  pure def inv_uninstalled_clean(s: State): bool =
    not(s.installed) implies IDS.forall(i => f(s, i).block == 0 and not(f(s, i).header))
  // 3. Jamais un bloc plus récent que Tokenade.
  pure def inv_block_not_newer(s: State): bool = IDS.forall(i => f(s, i).block <= s.current)
  // 4. Pas de second exemplaire.
  pure def inv_no_double(s: State): bool = READ_ELSEWHERE.forall(i => f(s, i).block == 0)
}
