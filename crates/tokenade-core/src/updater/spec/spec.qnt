// -*- mode: Bluespec; -*-
// Spec du choix de mise à jour automatique (CDC.md). Elle fait autorité : le code la raffine.
// Contrat local : la vérification du manifeste signé est supposée juste (autre contrat).
module spec {
  type Actor = { id: str, role: str }
  // choice : "unset" | "on" | "off" ; asked : questions posées ; applied : mises à jour automatiques installées ;
  // appliedOff : mises à jour installées alors que le choix valait off ou que la variable était posée.
  type Machine = { choice: str, asked: int, applied: int, appliedOff: int }
  type State = { machines: int -> Machine, envOff: bool, releases: int }
  // flag : "" | "on" | "off" | "both" ; answer : réponse à la question, "yes" | "no" | "" (vide = oui)
  type Params = { id: int, flag: str, answer: str }

  pure val ID_LIST = [1]
  pure val IDS = Set(1)
  pure val ACTORS = Set({ id: "ana", role: "user" }, { id: "codex", role: "agent" })
  pure val SYSTEM = { id: "system", role: "system" }
  pure val PARAMS = tuples(Set("", "on", "off", "both"), Set("yes", "no", "")).map(((f, a)) => { id: 1, flag: f, answer: a })
  pure val ENUM_machines_choice = Set("unset", "on", "off")
  pure val TERMINAL_machines_choice = Set()
  pure val RELEASE_MAX = 3
  pure val INIT: State = {
    machines: Map(1 -> { choice: "unset", asked: 0, applied: 0, appliedOff: 0 }),
    envOff: false, releases: 0
  }

  pure def m(s: State, i: int): Machine = s.machines.get(i)
  pure def setChoice(s: State, i: int, c: str): State = s.with("machines", s.machines.set(i, m(s, i).with("choice", c)))
  pure def answerChoice(a: str): str = if (a == "no") "off" else "on"

  // 2, 3 et 4. Installer
  pure def can_consent_install(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_consent_install(s: State, p: Params): bool = s.machines.keys().contains(p.id) and p.flag != "both"
  pure def post_consent_install(s: State, a: Actor, p: Params): State =
    if (not(pre_consent_install(s, p))) s
    else if (p.flag == "on" or p.flag == "off") setChoice(s, p.id, p.flag)
    else if (a.role == "user" and m(s, p.id).choice == "unset")
      s.with("machines", s.machines.set(p.id,
        m(s, p.id).with("choice", answerChoice(p.answer)).with("asked", m(s, p.id).asked + 1)))
    else s
  pure def ret_consent_install(s0: State, s1: State, a: Actor, p: Params): int =
    if (pre_consent_install(s0, p)) 0 else 2

  // 5. Changer d'avis
  pure def can_consent_set(s: State, a: Actor, p: Params): bool = a.role == "user" or a.role == "agent"
  pure def pre_consent_set(s: State, p: Params): bool =
    s.machines.keys().contains(p.id) and (p.flag == "on" or p.flag == "off")
  pure def post_consent_set(s: State, a: Actor, p: Params): State =
    if (not(pre_consent_set(s, p))) s else setChoice(s, p.id, p.flag)
  pure def ret_consent_set(s0: State, s1: State, a: Actor, p: Params): int =
    if (pre_consent_set(s0, p)) 0 else 2

  // 6. Vérification quotidienne : installe la version publiée si le choix le permet.
  pure def updatesAllowed(s: State, i: int): bool = m(s, i).choice != "off" and not(s.envOff)
  pure def can_update_apply(s: State, a: Actor, p: Params): bool = a.role == "system"
  pure def pre_update_apply(s: State, p: Params): bool =
    s.machines.keys().contains(p.id) and m(s, p.id).applied < s.releases and updatesAllowed(s, p.id)
  pure def post_update_apply(s: State, a: Actor, p: Params): State =
    if (not(pre_update_apply(s, p))) s
    else s.with("machines", s.machines.set(p.id, m(s, p.id)
      .with("applied", m(s, p.id).applied + 1)
      .with("appliedOff", m(s, p.id).appliedOff + (if (updatesAllowed(s, p.id)) 0 else 1))))

  // Le monde : une version est publiée ; la variable d'environnement est posée ou retirée.
  pure def env_release_pre(s: State): bool = s.releases < RELEASE_MAX
  pure def env_release_post(s: State): State = s.with("releases", s.releases + 1)
  pure def env_envSet_pre(s: State): bool = not(s.envOff)
  pure def env_envSet_post(s: State): State = s.with("envOff", true)
  pure def env_envUnset_pre(s: State): bool = s.envOff
  pure def env_envUnset_post(s: State): State = s.with("envOff", false)

  // 6. Rien d'installé contre le choix.
  pure def inv_no_update_against_choice(s: State): bool = IDS.forall(i => m(s, i).appliedOff == 0)
  // 2. Une seule question, et elle laisse un choix.
  pure def inv_asked_once(s: State): bool = IDS.forall(i => m(s, i).asked <= 1)
  pure def inv_asked_recorded(s: State): bool = IDS.forall(i => m(s, i).asked > 0 implies m(s, i).choice != "unset")
}
