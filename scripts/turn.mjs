// One at a time: node scripts/turn.mjs <name> <command> [arguments...]. Everyone who uses the same name waits for their turn.
import fs from 'node:fs'; import { spawnSync } from 'node:child_process';
const [name, cmd, ...args] = process.argv.slice(2); if (!name || !cmd || !/^[a-z]+$/.test(name)) throw new Error('turn.mjs <name> <command> [arguments...]');
const lock = `target/turn-${name}`; fs.mkdirSync('target', { recursive: true }); const alive = p => { try { process.kill(p, 0); return true } catch (e) { return e.code === 'EPERM' } };
for (;;) { try { fs.writeFileSync(lock, String(process.pid), { flag: 'wx' }); break } catch (e) { if (e.code !== 'EEXIST') throw e; let p = NaN; try { p = +fs.readFileSync(lock, 'utf8') } catch {} if (p && !alive(p)) { try { fs.unlinkSync(lock) } catch {} } else await new Promise(r => setTimeout(r, 1000 + Math.random() * 1000)) } }
const r = spawnSync(cmd, args, { stdio: 'inherit' }); fs.unlinkSync(lock); process.exit(r.status ?? 1);
