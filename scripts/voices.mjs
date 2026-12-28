// Makes the banks of voices for the ground crew and the weather broadcast out of the recordings in assets-src/voices/raw.
//   node scripts/voices.mjs            cut everything into assets/voices/{crew,information}
//   node scripts/voices.mjs verify [role [recording...]]     let whisper write down every finished recording and list those it does not understand
// Every recording is a real person speaking; nothing here makes a voice. Joined pieces are always of the same speaker.
import fs from 'node:fs'; import path from 'node:path';
import { root, read, write, part, trim, even, join, quietest, listen, plain } from './voices-tools.mjs';
const RAW = path.join(root, 'assets-src/voices/raw'), OUT = path.join(root, 'assets/voices');
const sets = { allison: ['core-sounds-en-sln16-1.6.1', 'extra-sounds-en-sln16-1.5.2'], jay: ['core-sounds-en_GB-sln16-1.6.1', 'extra-sounds-en_GB-sln16-1.5.2'] };
const find = (who, name) => { for (const s of sets[who]) for (const d of ['', 'wx', 'ha']) { const f = path.join(RAW, `asterisk-${s}`, d, `${name}.sln16`); if (fs.existsSync(f)) return f } throw Error(`${who} has no ${name}`) };
/** "name", "name@from-to" (seconds, moved to the quietest point nearby, but a beginning at 0 stays there: the k of "kilometers" is short), or several with + between them for words that grow together. */
const make = (who, recipe) => trim(join(recipe.split('+').map(r => { const [name, span] = r.split('@'), s = read(find(who, name)); if (!span) return trim(s, { keep: 0.004 }); const [a, b] = span.split('-').map(Number); return trim(part(s, a ? quietest(s, a, 0.03) : 0, quietest(s, b, 0.03)), { keep: 0.004 }) }), -0.02));

const DIGITS = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'];
const ICAO = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot', 'golf', 'hotel', 'india', 'juliet', 'kilo', 'lima', 'mike', 'november', 'oscar', 'papa', 'quebec', 'romeo', 'sierra', 'tango', 'uniform', 'victor', 'whiskey', 'xray', 'yankee', 'zulu'];
const common = { ...Object.fromEntries(DIGITS.map((w, i) => [w, `digits/${i}`])), ...Object.fromEntries(ICAO.map(w => [w, `phonetic/${w[0]}_p`])) };
const TEENS = ['ten', 'eleven', 'twelve', 'thirteen', 'fourteen', 'fifteen', 'sixteen', 'seventeen', 'eighteen', 'nineteen'], TENS = ['twenty', 'thirty', 'forty', 'fifty', 'sixty', 'seventy', 'eighty', 'ninety'];
const same = names => Object.fromEntries(names.map(n => [n.replaceAll('-', ' '), n]));

const BANKS = {
  information: { who: 'allison', phrases: { ...common, hundred: 'digits/hundred', thousand: 'digits/thousand', minus: 'digits/minus', information: 'information', runway: 'office-iguanas@1.60-2.03+highway@0.32-0.76',
    wind: 'wind', degrees: 'degrees', knots: 'knots', gusting: 'gusting-to@0-0.55', visibility: 'visibility', kilometers: 'kilometers-per-hour@0-0.64', meters: 'meters', rain: 'rain', snow: 'snow', thunderstorm: 'thunderstorm', fog: 'fog', clear: 'clear', scattered: 'scattered', feet: 'feet', temperature: 'temperature', 'dew point': 'dew-point', qnh: 'letters/q+letters/n+letters/h', light: 'light' },
    // The same in other words, where the usual word was never recorded.
    instead: { few: ['partly cloudy', 'partly', 'cloudy'], broken: ['mostly cloudy', 'mostly', 'cloudy'], overcast: ['cloudy', 'cloudy'], calm: ['light', 'light'] } },
  crew: { who: 'jay', phrases: { ...common, ...Object.fromEntries(TEENS.map((w, i) => [w, `digits/${i + 10}`])), ...Object.fromEntries(TENS.map((w, i) => [w, `digits/${20 + 10 * i}`])), hundred: 'digits/hundred', thousand: 'digits/thousand',
    ...same(['good-morning', 'good-afternoon', 'good-evening', 'hello', 'welcome', 'connecting', 'connected', 'disconnected', 'connection-failed', 'one-moment-please', 'hang-on-a-second', 'goodbye', 'please-try-again-later', 'please-try-again', 'an-error-has-occurred', 'are-you-still-there', 'shall-i-try-again', 'access-granted', 'access-denied', 'cancelled', 'initiated', 'initiating', 'in-service', 'power-failure', 'im-sorry', 'minutes', 'minute', 'seconds', 'second', 'hours',
      'clear', 'open', 'locked', 'unlocked', 'on', 'off', 'now', 'available', 'unavailable', 'activated', 'removed', 'added', 'steady', 'slow', 'slowly', 'moving', 'up', 'down', 'back', 'front', 'side', 'door', 'doors', 'window', 'lights', 'station', 'maintenance', 'security', 'operations', 'weather', 'traffic', 'position', 'emergency', 'time', 'north', 'northeast', 'east', 'southeast', 'south', 'southwest', 'west', 'northwest', 'and', 'is', 'has-been']),
    'thank you': 'auth-thankyou', 'is not yet connected': 'not-yet-connected', 'thank you for your patience': 'queue-thankyou', 'thank you for your cooperation': 'thank-you-cooperation', 'please wait a moment': 'wait-moment', 'please hold': 'pls-hold-silent30@0-1.6', 'were sorry': 'were-sorry', 'your attention is required': 'attention-required', 'i dont understand': 'i-dont-understand', 'something is terribly wrong': 'something-terribly-wrong', 'do you wish to continue': 'wish-to-continue', no: 'vm-no' }, instead: {} },
};

/** Words that sound alike are alike. */
const sound = t => plain(t).join(' ').replace(/\b(for|fore)\b/g, 'four').replace(/\b(to|too)\b/g, 'two').replace(/\bwon\b/g, 'one').replace(/\bate\b/g, 'eight').replace(/\bnorth (east|west)\b/g, 'north$1').replace(/\bsouth (east|west)\b/g, 'south$1').replace(/\bx ray\b/g, 'xray').replace(/\bq n h\b/g, 'qnh').replace(/\bmetres\b/g, 'meters').replace(/\bkilometres\b/g, 'kilometers').replace(/\bjuliette?\b/g, 'juliet').replace(/\balfa\b/g, 'alpha').replace(/\bwhisky\b/g, 'whiskey').replace(/\bgood bye\b/g, 'goodbye');

if (process.argv[2] === 'verify') {
  for (const role of process.argv[3] ? [process.argv[3]] : Object.keys(BANKS)) {
    const dir = path.join(OUT, role), index = JSON.parse(fs.readFileSync(path.join(dir, 'index.json'), 'utf8')), files = [...new Set(Object.values(index).flat())].filter(f => process.argv.length < 5 || process.argv.slice(4).includes(f.slice(0, -4))); let good = 0;
    for (const h of listen(files.map(f => path.join(dir, f)))) { const want = Object.entries(index).filter(([, f]) => f.includes(path.basename(h.file))).map(([p]) => p), got = sound(h.text); if (want.some(p => sound(p) === got)) good++; else console.log(`${role}: "${want.join('", "')}" is heard as "${h.text}"`) }
    console.log(`${role}: ${good} of ${files.length} understood word for word`);
  }
} else for (const [role, { who, phrases, instead }] of Object.entries(BANKS)) {
  const dir = path.join(OUT, role), index = {}; let bytes = 0, missing = [];
  const save = (phrase, s) => { const f = `${phrase.replaceAll(' ', '-')}.wav`; write(path.join(dir, f), even(s)); bytes += fs.statSync(path.join(dir, f)).size; index[phrase] = [f] };
  for (const [phrase, recipe] of Object.entries(phrases)) try { save(phrase, make(who, recipe)) } catch (e) { missing.push(`${phrase} (${e.message})`) }
  for (const [phrase, [name, ...words]] of Object.entries(instead)) { save(name, trim(join(words.map(w => make(who, w)), 0.03))); index[phrase] = index[name] }
  fs.writeFileSync(path.join(dir, 'index.json'), JSON.stringify(index, null, 1)); console.log(`${role}: ${Object.keys(index).length} phrases, ${(bytes / 1e6).toFixed(1)} MB${missing.length ? `\n  not found: ${missing.join(', ')}` : ''}`);
}
