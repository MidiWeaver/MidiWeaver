/** What the page says on stage, and to go there. */
const nbsp = "\u00a0";

const fr = {
  title: "Concert",
  go: "Passer en concert",
  goHelp:
    "Montre les scènes, la charge et Panic. Rien d’autre ne peut changer, sur aucun écran.",
  withSwitch: "Avec un interrupteur",
  wired: "Tant qu’il est enclenché, la page reste en concert. Il doit être câblé au Raspberry Pi.",
  noSwitch: "Aucun interrupteur",
  boxLocked: (name: string) =>
    `Son interrupteur est interne, et la box est verrouillée${nbsp}: ${name}.`,
  boxNone: "Aucun interrupteur interne ne le fait, et la box est verrouillée.",

  leave: "Garder appuyé pour quitter",
  tooShort: "Gardez appuyé une seconde.",
  lockedBy: (name: string) => `Verrouillé par ${name}`,
  unlock: "Basculez cet interrupteur pour quitter.",
  playing: "En cours",
  calm: "Tout est relâché",
  gone: (name: string) => `${name} est débranché`,
  goneHelp: "Rebranchez-le : il reprend tout seul, là où en est la scène.",
  late: (names: string, several: boolean) =>
    several ? `Les câbles de ${names} sont en retard` : `Le câble de ${names} est en retard`,
  lateHelp: "Il y passe plus de messages qu’il ne peut en porter.",
  over: "Le concert est terminé",
  overHelp:
    "La page est de nouveau comme avant, sur tous les écrans. Un brouillon en cours est toujours là.",
  back: "Revenir à la page",
  again: "Repasser en concert",
};

export type StageWords = typeof fr;

const en: StageWords = {
  title: "Live",
  go: "Go live",
  goHelp: "Shows the scenes, the load and Panic. Nothing else can change, on any screen.",
  withSwitch: "With a switch",
  wired: "While it is on, the page stays live. It must be wired to the Raspberry Pi.",
  noSwitch: "No switch",
  boxLocked: (name) => `Its switch is built-in, and the box is locked: ${name}.`,
  boxNone: "No built-in switch does it, and the box is locked.",

  leave: "Hold to leave",
  tooShort: "Hold it for one second.",
  lockedBy: (name) => `Locked by ${name}`,
  unlock: "Flip this switch to leave.",
  playing: "Playing",
  calm: "Everything is released",
  gone: (name) => `${name} is unplugged`,
  goneHelp: "Plug it in again: it goes on by itself, where the scene is.",
  late: (names, several) =>
    several ? `The cables of ${names} are late` : `The cable of ${names} is late`,
  lateHelp: "It gets more messages than it can carry.",
  over: "The show is over",
  overHelp: "The page is as before again, on every screen. A draft that was going on is still there.",
  back: "Back to the page",
  again: "Go live again",
};

export const STAGE_WORDS = { fr, en };
