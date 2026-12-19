// -*- mode: Bluespec; -*-
// Spec des fichiers de règles globaux des agents (CDC.md). Elle fait autorité : le code la raffine.
// Contrat local : la détection des agents et la mémoire des options d'installation sont supposées justes.
module spec {
  type Actor = { id: str, role: str }
  // block : "none" | "old" (écrit par une version précédente) | "current" ; user : le fichier porte du contenu de
  // l'utilisateur ; userSeen : ce que l'utilisateur y a écrit (fantôme, pour la règle 1).
  type RuleFile = { exists: bool, block: str, user: bool, userSeen: bool }
  // only : "all" ou l'agent de `--only` ; grok : Grok est présent sur la machine (Claude et Codex le sont toujours).
  type Install = { installed: bool, only: str, grok: bool }
  type State = { files: int -> RuleFile, installs: int -> Install }
  type Params = { agent: str }

  // Fichier 1 : Claude Code ; 2 : Codex ; 3 : Grok, qui lit aussi le fichier 1.
  pure val IDS = Set(1, 2, 3)
  pure val ID_LIST = [1, 2, 3]
  pure val CLAUDE = 1
  pure val GROK = 3
  pure val AGENT_OF = Map(1 -> "claude-code", 2 -> "codex", 3 -> "grok")
  pure val ACTORS = Set({ id: "ana", role: "user" }, { id: "codex", role: "agent" })
  pure val SYSTEM = { id: "system", role: "system" }
  // "codx" : une faute de frappe.
  pure val PARAMS = Set("claude-code", "codex", "grok", "codx").map(a => { agent: a })
  pure val ENUM_files_block = Set("none", "old", "current")
  pure val ENUM_installs_only = Set("all", "claude-code", "codex", "grok")
  pure val NO_FILE: RuleFile = { exists: false, block: "none", user: false, userSeen: false }
  pure val INIT: State = {
    files: Map(1 -> NO_FILE, 2 -> NO_FILE, 3 -> NO_FILE),
    installs: Map(1 -> { installed: false, only: "all", grok: false })
  }

  pure def f(s: State, i: int): RuleFile = s.files.get(i)
  pure def machine(s: State): Install = s.installs.get(1)
  pure def withMachine(s: State, n: Install): State = s.with("installs", s.installs.set(1, n))
  pure def isPresent(s: State, i: int): bool = i != GROK or machine(s).grok
  // Le périmètre : les agents présents que l'installation couvre.
  pure def covered(s: State, i: int): bool =
    isPresent(s, i) and (machine(s).only == "all" or machine(s).only == AGENT_OF.get(i))
  // 4. Grok lit le bloc de Claude, s'il y est ou s'il va y être écrit.
  pure def readsElsewhere(s: State, i: int): bool =
    i == GROK and (covered(s, CLAUDE) or f(s, CLAUDE).block != "none")

  // 1 et 6 : retirer le bloc ; le fichier disparaît s'il ne garde rien de l'utilisateur.
  pure def strip(r: RuleFile): RuleFile =
    if (r.block == "none") r else r.with("block", "none").with("exists", r.user)

  // 2, 3 et 4 : écrire le bloc courant, ou le retirer chez un agent qui le lit ailleurs.
  pure def ensureFile(s: State, i: int): RuleFile =
    if (not(covered(s, i))) f(s, i)
    else if (readsElsewhere(s, i)) strip(f(s, i))
    else f(s, i).with("exists", true).with("block", "current")
  pure def ensureAll(s: State): State = s.with("files", s.files.keys().mapBy(i => ensureFile(s, i)))
  pure def installWith(s: State, o: str): State =
    ensureAll(withMachine(s, machine(s).with("installed", true).with("only", o)))

  // 2. Installer : avec le périmètre mémorisé, pour un seul agent, ou en oubliant le périmètre (`--defaults`).
  pure def can_scaffold_install(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_scaffold_install(s: State, p: Params): bool = true
  pure def post_scaffold_install(s: State, a: Actor, p: Params): State = installWith(s, machine(s).only)
  pure def ret_scaffold_install(s0: State, s1: State, a: Actor, p: Params): int = 0

  pure def can_scaffold_install_all(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_scaffold_install_all(s: State, p: Params): bool = true
  pure def post_scaffold_install_all(s: State, a: Actor, p: Params): State = installWith(s, "all")
  pure def ret_scaffold_install_all(s0: State, s1: State, a: Actor, p: Params): int = 0

  pure def can_scaffold_install_only(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_scaffold_install_only(s: State, p: Params): bool =
    IDS.exists(i => AGENT_OF.get(i) == p.agent and isPresent(s, i))
  pure def post_scaffold_install_only(s: State, a: Actor, p: Params): State =
    if (pre_scaffold_install_only(s, p)) installWith(s, p.agent) else s
  pure def ret_scaffold_install_only(s0: State, s1: State, a: Actor, p: Params): int =
    if (pre_scaffold_install_only(s0, p)) 0 else 1

  // 5. Réparer : rien sans installation.
  pure def can_scaffold_repair(s: State, a: Actor, p: Params): bool = a.role == "system"
  pure def pre_scaffold_repair(s: State, p: Params): bool = true
  pure def post_scaffold_repair(s: State, a: Actor, p: Params): State =
    if (machine(s).installed) ensureAll(s) else s

  // 6. Désinstaller
  pure def can_scaffold_uninstall(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_scaffold_uninstall(s: State, p: Params): bool = true
  pure def post_scaffold_uninstall(s: State, a: Actor, p: Params): State =
    withMachine(s, machine(s).with("installed", false).with("only", "all"))
      .with("files", s.files.keys().mapBy(i => strip(f(s, i))))
  pure def ret_scaffold_uninstall(s0: State, s1: State, a: Actor, p: Params): int = 0

  // Le monde : l'utilisateur écrit dans un fichier, installe Grok, une version change le texte du bloc.
  pure def writeNotes(s: State, i: int): State =
    s.with("files", s.files.set(i, f(s, i).with("exists", true).with("user", true).with("userSeen", true)))
  pure def env_claudeNotes_pre(s: State): bool = not(f(s, 1).user)
  pure def env_claudeNotes_post(s: State): State = writeNotes(s, 1)
  pure def env_codexNotes_pre(s: State): bool = not(f(s, 2).user)
  pure def env_codexNotes_post(s: State): State = writeNotes(s, 2)
  pure def env_grokAppears_pre(s: State): bool = not(machine(s).grok)
  pure def env_grokAppears_post(s: State): State = withMachine(s, machine(s).with("grok", true))
  pure def env_newLesson_pre(s: State): bool = IDS.exists(i => f(s, i).block == "current")
  pure def env_newLesson_post(s: State): State =
    s.with("files", s.files.keys().mapBy(i =>
      if (f(s, i).block == "current") f(s, i).with("block", "old") else f(s, i)))

  // 1. Le contenu de l'utilisateur n'est changé par aucune action de Tokenade.
  pure def inv_user_kept(s: State): bool =
    IDS.forall(i => f(s, i).user == f(s, i).userSeen and (f(s, i).user implies f(s, i).exists))
  // 7. Rien de vide : un fichier présent porte le bloc ou du contenu de l'utilisateur.
  pure def inv_no_empty_file(s: State): bool =
    IDS.forall(i => f(s, i).exists iff (f(s, i).block != "none" or f(s, i).user))
  // 5 et 6. Pas installé, aucun bloc nulle part.
  pure def inv_uninstalled_clean(s: State): bool =
    not(machine(s).installed) implies IDS.forall(i => f(s, i).block == "none")
  // 4. Grok, s'il est couvert, n'a pas deux exemplaires.
  pure def inv_no_double(s: State): bool =
    (machine(s).installed and covered(s, GROK)) implies
      not(f(s, CLAUDE).block != "none" and f(s, GROK).block != "none")
}
