// Packs the desktop version (play/) so that it runs on another PC: real files instead of links, no settings, no map cache, with credits.
//   node scripts/share.mjs            makes share/Altiport
import fs from 'node:fs'; import path from 'node:path'; const root = path.resolve(import.meta.dirname, '..'), to = path.join(root, 'share/Altiport'), at = p => path.join(root, p);
if (fs.existsSync(to)) throw Error('share/Altiport is there already');
const REDIST = 'C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT';
// Version control and what drawings and models were made from: the game never reads those.
const skip = /[\\/](\.git|\.github|\.gitignore|\.gitattributes|node_modules)$|\.(xcf|blend\d?|psd|kra|orig|bak|zip|rar|7z)$/i; let left = 0;
const copy = (from, dest) => fs.cpSync(at(from), path.join(to, dest ?? from), { recursive: true, dereference: true, filter: f => { if (!skip.test(f)) return true; left++; return false } });
fs.mkdirSync(to, { recursive: true }); fs.copyFileSync(at('play/Altiport.exe'), path.join(to, 'Altiport.exe')); copy('play/assets', 'assets'); copy('assets-src/fgdata'); copy('docs/credits', 'credits');
for (const d of ['c172p', 'x-DR400-dauphin/DR400-dauphin', 'x-dhc6/dhc6', 'x-PC-6/PC-6', 'x-a320/A320-family', 'x-787-family/787-family', 'x-A350XWB/A350XWB', 'x-A380-omega/A380-omega']) copy('assets-src/aircraft/' + d);
for (const f of ['msvcp140', 'vcruntime140', 'vcruntime140_1']) fs.copyFileSync(`${REDIST}/${f}.dll`, path.join(to, f + '.dll')); for (const d of ['data', 'photos', 'shots']) fs.mkdirSync(path.join(to, d));
fs.writeFileSync(path.join(to, 'READ ME FIRST.txt'), `ALTIPORT - test version

1. Unzip the whole folder first. Do not start the game from inside the zip.
2. Open the folder and double-click Altiport.exe.
3. Windows may say it does not know this program. Click "More info", then "Run anyway".
4. Stay online: the map downloads while you fly, so the first minutes at a new place are the slowest. Expect 100 to 200 MB for each new area.

Keys: K lists them all. J is the radio: file a flight plan there, then ask for clearance. Enter types to air traffic control.
In the A320, D opens the flight computer. The 787, A350 and A380 take the flight plan you file by radio. "Be the controller" in the menu puts you in the tower.

Needs: Windows 10 or 11 (64-bit) and a proper graphics card. If it stutters, choose lower graphics in the settings.
If it crashes, send back the file data\\last-crash.txt.

Free to pass on for testing, not for sale. Who made the aircraft, voices and maps is in the credits folder.
`.replace(/\n/g, '\r\n'));
console.log('ready,', left, 'things left out');
