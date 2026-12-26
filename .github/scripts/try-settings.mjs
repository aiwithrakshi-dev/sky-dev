// Fills in what a user would set, so that the app can be looked at.
import { DatabaseSync } from "node:sqlite";
import path from "node:path";
const db = new DatabaseSync(path.join(process.env.APPDATA, "com.aiwithrakshi.Sky-Dev", "sky-dev.db"));
const tables = db.prepare("SELECT name, sql FROM sqlite_master").all();
console.log(tables.map(({ sql }) => sql).join("\n"));
const model = { provider: "compatible", model: { id: "test-model", name: "test-model", vision: null, tools: null, audio: null, price: null }, tested: true };
const set = (name, value) => db.prepare("INSERT INTO setting (name, value) VALUES (?, ?) ON CONFLICT (name) DO UPDATE SET value = excluded.value").run(name, JSON.stringify(value));
set("models", { roles: { planner: model, decider: model, transcriber: model }, serverAddress: "http://localhost:11434/v1", speechHere: { model: null } });
set("preferences", { allowed: true, hears: true, mode: "control", caution: "dangerous" });
set("voice", { name: "Hey Jarvis", hearsName: true });
console.log(db.prepare("SELECT name, value FROM setting").all());
