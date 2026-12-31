/** Everything that the page says. */
import { DEVICE_WORDS } from "./words-devices";
import { PATCH_WORDS } from "./words-patches";
import { SETUP_WORDS } from "./words-setup";
import { STAGE_WORDS } from "./words-stage";

export type Language = "fr" | "en";

/** French signs stay with the word before them. */
const nbsp = "\u00a0";

const percentFr = (share: number, digits = 0) =>
  `${share.toFixed(digits).replace(".", ",").replace("-", "−")}${nbsp}%`;
const percentEn = (share: number, digits = 0) =>
  `${share.toFixed(digits).replace("-", "−")}%`;

const listOf = (and: string) => (items: string[]) =>
  items.length < 2
    ? (items[0] ?? "")
    : `${items.slice(0, -1).join(", ")} ${and} ${items[items.length - 1]}`;

const fr = {
  devices: DEVICE_WORDS.fr,
  patch: PATCH_WORDS.fr,
  board: SETUP_WORDS.fr,
  stage: STAGE_WORDS.fr,
  files: {
    title: "Fichiers",
    edit: "Modifier le texte",
    changed: "modifié",
    wrong: "à corriger",
    gone: "Ce fichier n’existe pas.",
    help: "Ces fichiers sont ceux que les autres pages remplissent : ce que vous écrivez ici y apparaît dès qu’il n’y a plus d’erreur, et vos commentaires restent.",
  },
  percent: percentFr,
  seconds: (time: number) => `${time.toFixed(1).replace(".", ",")}${nbsp}s`,
  and: listOf("et"),
  languageNext: "EN",
  languageLabel: "Read in English",
  toDark: "Passer en sombre",
  toLight: "Passer en clair",
  sections: "Sections",
  setup: "Setup",
  panic: "Panic",

  codeTitle: "Le code de cette installation",
  codeHelp: "Sur le Raspberry Pi, cette commande l’affiche :",
  code: "Code",
  enter: "Entrer",
  wrongCode: "Ce n’est pas ce code.",
  noServer: "MidiWeaver ne répond pas.",
  offline: "Connexion perdue. Nouvel essai…",
  waiting: "Lecture de la configuration…",
  notRunning: "Le moteur ne tourne pas : rien n’est joué.",
  engineWaits: "Le moteur attend une configuration correcte : rien n’est joué.",
  errors: "La configuration a des erreurs",
  errorsHelp: "Touchez une erreur pour la corriger.",
  warnings: "À vérifier",
  atLine: (file: string, line: number | null) =>
    line === null ? file : `${file}, ligne ${line}`,
  close: "Fermer",

  scenes: "Scènes",
  everyScene: "Toutes les scènes",
  everyBadge: "toutes les scènes",
  playing: "En cours",
  switchTo: (scene: string) => `Passer à ${scene}`,
  showAll: "Tout montrer",
  tap: "Touchez un élément pour voir ce qui lui est lié.",
  everySays: "Ces routes restent actives dans toutes les scènes.",
  startedBy: (what: string) => `Lancée par ${what}.`,
  startedAt: (positions: string, by: string, several: boolean) =>
    `Lancée par ${several ? "les positions" : "la position"} ${positions} de ${by}.`,
  firstScene: "La première scène.",
  neverStarted: "Rien ne la lance.",
  sends: (to: string, what: string) => `Envoie à ${to}${nbsp}: ${what}.`,
  bank: "banque",
  program: "programme",
  on: "on",
  off: "off",

  types: {
    midi: "MIDI",
    note: "Notes seules",
    unipolar: `0 à 100${nbsp}%`,
    bipolar: `−100 à 100${nbsp}%`,
    on_off: "on / off",
    selector: "Position",
  },
  squarePlug: "Une prise carrée règle un paramètre",
  filteredLegend: `Retiré de «${nbsp}Tous ses messages${nbsp}»`,
  sharedLegend: "Y passe aussi",

  inputs: "Entrées",
  patches: "Patches",
  outputs: "Sorties",
  wired: "câblé",
  locked: "verrouillé",
  builtIn: "Interne",
  away: "débranché",
  allMessages: "Tous ses messages",
  nowhere: "ne va nulle part",
  toRoutes: (count: number) => `vers ${count} routes`,
  except: (name: string) => `sauf ${name}`,
  exceptMany: (count: number) => `sauf ${count} contrôles`,
  filtered: `retiré de «${nbsp}Tous ses messages${nbsp}»`,
  shared: `passe aussi dans «${nbsp}Tous ses messages${nbsp}»`,
  channel: (channel: number) => `canal ${channel}`,
  starts: (scene: string) => `lance ${scene}`,
  picksScene: "choisit la scène",
  picks: (position: string) => `choisit ${position}`,
  setsTempo: "règle le tempo",
  playsClock: "départ et arrêt",
  givesTempo: "donne le tempo",
  panics: "arrête tout",
  locks: "passe en concert",
  buttons: (count: number) => (count > 1 ? `${count} boutons` : "1 bouton"),
  sets: (parameter: string) => `règle ${parameter}`,

  systemPatches: {
    thru: ["Direct", "Laisse tout passer"],
    set_channel: ["Canal", "Change le canal"],
    to_cc: ["CC", "Fait un CC"],
    to_note: ["Note", "Fait une note"],
  } as Record<string, [string, string]>,
  toChannel: (channel: number) => `Passe tout sur le canal ${channel}`,

  channelTitle: (channel: number) => `Canal ${channel}`,
  sameChannel: "Canal d’origine",
  anyChannel: "Tout l’appareil",
  messages: {
    note: "Notes",
    cc: "CC",
    pitchbend: "Pitch bend",
    program: "Programme",
    aftertouch: "Aftertouch",
    clock: "Horloge",
    sysex: "SysEx",
    other: "Autres messages",
  },
  asIs: (control: string) => `${control}, tel quel`,
  receivesNothing: "Ne reçoit rien ici",
  clash:
    `Plusieurs routes bougent ce CC${nbsp}: la dernière à bouger gagne. ` +
    "Pour les ajouter, réunissez-les dans un patch avec Somme.",

  load: "Charge du CPU et des sorties",
  engine: "Moteur",
  interface: "Interface",
  system: "Système",
  ofCore: (share: string) => `, soit ${share} d’un cœur`,
  onTime: "à l’heure",
  late: (time: string) => `${time} de retard`,
  ofCable: (share: string) => `${share} du câble`,
  perSecond: (count: number) => `${count} messages/s`,
  lateHelp:
    "Un câble DIN reçoit plus de messages qu’il ne peut en porter. " +
    "Rien n’est perdu, mais tout arrive en retard.",
};

export type Words = typeof fr;

const en: Words = {
  devices: DEVICE_WORDS.en,
  patch: PATCH_WORDS.en,
  board: SETUP_WORDS.en,
  stage: STAGE_WORDS.en,
  files: {
    title: "Files",
    edit: "Edit the text",
    changed: "changed",
    wrong: "to correct",
    gone: "There is no such file.",
    help: "The other pages fill in these same files: what you write here appears there as soon as nothing is wrong, and your comments stay.",
  },
  percent: percentEn,
  seconds: (time) => `${time.toFixed(1)} s`,
  and: listOf("and"),
  languageNext: "FR",
  languageLabel: "Lire en français",
  toDark: "Switch to dark",
  toLight: "Switch to light",
  sections: "Sections",
  setup: "Setup",
  panic: "Panic",

  codeTitle: "The code of this setup",
  codeHelp: "On the Raspberry Pi, this command shows it:",
  code: "Code",
  enter: "Enter",
  wrongCode: "This is not the code.",
  noServer: "MidiWeaver does not answer.",
  offline: "Connection lost. Trying again…",
  waiting: "Reading the configuration…",
  notRunning: "The engine is not running: nothing plays.",
  engineWaits: "The engine waits for a valid configuration: nothing plays.",
  errors: "The configuration has errors",
  errorsHelp: "Click on one to correct it.",
  warnings: "To check",
  atLine: (file, line) => (line === null ? file : `${file}, line ${line}`),
  close: "Close",

  scenes: "Scenes",
  everyScene: "Every scene",
  everyBadge: "every scene",
  playing: "On stage",
  switchTo: (scene) => `Switch to ${scene}`,
  showAll: "Show everything",
  tap: "Tap anything to see only what it is linked to.",
  everySays: "These routes stay active whatever the scene.",
  startedBy: (what) => `Started by ${what}.`,
  startedAt: (positions, by, several) =>
    `Started by ${several ? "positions" : "position"} ${positions} of ${by}.`,
  firstScene: "The first scene.",
  neverStarted: "Nothing starts it.",
  sends: (to, what) => `Sends to ${to}: ${what}.`,
  bank: "bank",
  program: "program",
  on: "on",
  off: "off",

  types: {
    midi: "MIDI",
    note: "Notes only",
    unipolar: "0 to 100%",
    bipolar: "−100 to 100%",
    on_off: "on / off",
    selector: "Position",
  },
  squarePlug: "A square plug sets a parameter",
  filteredLegend: "Taken out of “All its messages”",
  sharedLegend: "Also passes there",

  inputs: "Inputs",
  patches: "Patches",
  outputs: "Outputs",
  wired: "wired",
  locked: "locked",
  builtIn: "Built-in",
  away: "unplugged",
  allMessages: "All its messages",
  nowhere: "goes nowhere",
  toRoutes: (count) => `to ${count} routes`,
  except: (name) => `except ${name}`,
  exceptMany: (count) => `except ${count} controls`,
  filtered: "taken out of “All its messages”",
  shared: "also passes in “All its messages”",
  channel: (channel) => `channel ${channel}`,
  starts: (scene) => `starts ${scene}`,
  picksScene: "picks the scene",
  picks: (position) => `picks ${position}`,
  setsTempo: "sets the tempo",
  playsClock: "start and stop",
  givesTempo: "gives the tempo",
  panics: "stops everything",
  locks: "goes live",
  buttons: (count) => (count > 1 ? `${count} buttons` : "1 button"),
  sets: (parameter) => `sets ${parameter}`,

  systemPatches: {
    thru: ["Direct", "Lets everything through"],
    set_channel: ["Channel", "Changes the channel"],
    to_cc: ["CC", "Makes a CC"],
    to_note: ["Note", "Makes a note"],
  },
  toChannel: (channel) => `Moves everything to channel ${channel}`,

  channelTitle: (channel) => `Channel ${channel}`,
  sameChannel: "Channel as received",
  anyChannel: "The whole device",
  messages: {
    note: "Notes",
    cc: "CC",
    pitchbend: "Pitch bend",
    program: "Program",
    aftertouch: "Aftertouch",
    clock: "Clock",
    sysex: "SysEx",
    other: "Other messages",
  },
  asIs: (control) => `${control}, as it is`,
  receivesNothing: "Receives nothing here",
  clash:
    "Several routes move this CC: the last one to move wins. " +
    "To add them, put them in one patch with Sum.",

  load: "Load of the CPU and the outputs",
  engine: "Engine",
  interface: "Interface",
  system: "System",
  ofCore: (share) => `, ${share} of one core`,
  onTime: "on time",
  late: (time) => `${time} late`,
  ofCable: (share) => `${share} of the cable`,
  perSecond: (count) => `${count} messages/s`,
  lateHelp:
    "A DIN cable gets more messages than it can carry. " +
    "Nothing is lost, but everything arrives late.",
};

export const WORDS: Record<Language, Words> = { fr, en };
