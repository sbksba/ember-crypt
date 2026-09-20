// Translations and language selection.
//
// This is the only file holding player-facing copy: the rest of the codebase is
// English. Adding a language means adding one entry to `LANGUAGES` and one
// dictionary below — nothing else changes.
//
// Entries are either plain strings or functions taking arguments. `t()` handles
// both, so callers never care which.

export const LANGUAGES = [
  { code: 'fr', label: 'Français' },
  { code: 'en', label: 'English' },
];

export const DEFAULT_LANGUAGE = 'en';

const STORAGE_KEY = 'ember-crypt.lang';

const DICT = {
  en: {
    // Menu
    menuTagline: 'One room. Two minions. One warden.',
    menuLanguage: 'Language',
    menuPlay: 'Enter the crypt',
    menuCustom: 'Play a community map',
    menuLoadMap: 'Load this map',
    mapLoaded: (name) => `Loaded "${name}".`,
    mapRejected: (why) => `That map will not play: ${why}`,
    loading: 'Opening the crypt…',

    // HUD
    hudVitality: 'Vitality',
    hudAction: 'Action',
    hudEmber: 'Ember',
    hudRound: 'Round',
    hudSpeed: 'Animation speed',

    // Action bar
    btnUndo: 'Undo',
    btnEndTurn: 'End round',
    btnNewRun: 'New crypt',
    btnRestart: 'Play again',
    btnMenu: 'Menu',
    seedLabel: 'Seed',

    // Spells
    spellFireboltName: 'Firebolt',
    spellFireboltHelp: 'Straight line, 4 tiles. 3 damage.',
    spellFrostNovaName: 'Frost nova',
    spellFrostNovaHelp: 'All around you. 2 damage, target loses its turn.',
    spellBlinkName: 'Blink',
    spellBlinkHelp: 'Move 3 tiles, walls ignored.',

    // Actors
    actorPlayer: 'You',
    actorWretch: 'Ash wretch',
    actorWarden: 'Warden of the Chandelier',

    // In play
    apCost: (ap, ember) => `${ap} AP · ${ember} ember`,
    frozen: 'frozen',
    tileLabel: (col, row) => `tile ${col}, ${row}`,
    embersDying: (dmg) => `The embers die down — ${dmg} damage`,
    outOfRange: 'Target out of range for that spell.',
    nothingHere: 'Nothing to do on that tile.',
    actionRefused: (reason) => `Action refused (${reason}).`,
    victoryTitle: 'The Warden falls',
    defeatTitle: 'You fall',
    victoryBody: (rounds) => `The crypt is put out in ${rounds} rounds.`,
    defeatBody: (rounds) => `The crypt keeps you. ${rounds} rounds held.`,
    bootFailed: (msg) => `The crypt will not open: ${msg}`,
  },

  fr: {
    menuTagline: 'Une salle. Deux sbires. Un gardien.',
    menuLanguage: 'Langue',
    menuPlay: 'Entrer dans la crypte',
    menuCustom: 'Jouer une carte de la communauté',
    menuLoadMap: 'Charger cette carte',
    mapLoaded: (name) => `« ${name} » chargée.`,
    mapRejected: (why) => `Cette carte ne peut pas être jouée : ${why}`,
    loading: 'Ouverture de la crypte…',

    hudVitality: 'Vitalité',
    hudAction: 'Action',
    hudEmber: 'Braise',
    hudRound: 'Tour',
    hudSpeed: 'Vitesse des animations',

    btnUndo: 'Annuler',
    btnEndTurn: 'Finir le tour',
    btnNewRun: 'Nouvelle crypte',
    btnRestart: 'Recommencer',
    btnMenu: 'Menu',
    seedLabel: 'Graine',

    spellFireboltName: 'Trait de feu',
    spellFireboltHelp: 'Ligne droite, 4 cases. 3 dégâts.',
    spellFrostNovaName: 'Nova de givre',
    spellFrostNovaHelp: 'Tout autour. 2 dégâts, fait perdre son tour.',
    spellBlinkName: 'Clignement',
    spellBlinkHelp: 'Se déplace de 3 cases, murs ignorés.',

    actorPlayer: 'Vous',
    actorWretch: 'Sbire de cendre',
    actorWarden: 'Gardien du Chandelier',

    apCost: (ap, ember) => `${ap} PA · ${ember} braise${ember > 1 ? 's' : ''}`,
    frozen: 'gelé',
    tileLabel: (col, row) => `case ${col}, ${row}`,
    embersDying: (dmg) => `Les braises s'éteignent — ${dmg} dégât${dmg > 1 ? 's' : ''}`,
    outOfRange: 'Cible hors de portée pour ce sort.',
    nothingHere: 'Rien à faire sur cette case.',
    actionRefused: (reason) => `Action refusée (${reason}).`,
    victoryTitle: 'Le Gardien tombe',
    defeatTitle: 'Vous tombez',
    victoryBody: (rounds) => `La crypte est éteinte en ${rounds} tours.`,
    defeatBody: (rounds) => `La crypte vous garde. ${rounds} tours tenus.`,
    bootFailed: (msg) => `La crypte refuse de s'ouvrir : ${msg}`,
  },
};

let current = DEFAULT_LANGUAGE;

export function getLanguage() {
  return current;
}

export function setLanguage(code) {
  if (!DICT[code]) return current;
  current = code;
  document.documentElement.lang = code;
  try {
    localStorage.setItem(STORAGE_KEY, code);
  } catch {
    // Private browsing or storage disabled: the choice just will not persist.
  }
  return current;
}

/**
 * Picks a starting language: explicit URL parameter, then the stored choice,
 * then the browser's preference, then the default.
 */
export function detectLanguage() {
  const fromUrl = new URLSearchParams(location.search).get('lang');
  if (DICT[fromUrl]) return fromUrl;

  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (DICT[stored]) return stored;
  } catch {
    // Ignored: fall through to the browser preference.
  }

  for (const tag of navigator.languages ?? [navigator.language ?? '']) {
    const code = String(tag).slice(0, 2).toLowerCase();
    if (DICT[code]) return code;
  }
  return DEFAULT_LANGUAGE;
}

/** Looks up a key, falling back to English then to the key itself. */
export function t(key, ...args) {
  const entry = DICT[current]?.[key] ?? DICT[DEFAULT_LANGUAGE][key] ?? key;
  return typeof entry === 'function' ? entry(...args) : entry;
}

/**
 * Fills every element carrying `data-i18n` (text) or `data-i18n-title`
 * (tooltip). Call it once at boot and again whenever the language changes:
 * static markup and dynamic text then stay in step.
 */
export function applyStaticText(root = document) {
  root.querySelectorAll('[data-i18n]').forEach((el) => {
    el.textContent = t(el.dataset.i18n);
  });
  root.querySelectorAll('[data-i18n-title]').forEach((el) => {
    el.title = t(el.dataset.i18nTitle);
  });
}
