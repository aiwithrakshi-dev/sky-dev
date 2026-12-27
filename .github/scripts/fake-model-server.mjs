// Answers like a local model server, for testing the installed app. Wants the
// key "test-key-CANARY" once `--key` is given.
import { createServer } from "node:http";

const wantsKey = process.argv.includes("--key");
createServer((request, response) => {
  const allowed = !wantsKey || request.headers.authorization === "Bearer test-key-CANARY";
  response.writeHead(allowed ? 200 : 401, { "Content-Type": "application/json" });
  response.end(
    JSON.stringify(
      allowed
        ? { object: "list", data: [{ id: "test-model" }, { id: "another-model" }] }
        : { error: { message: "wrong key" } },
    ),
  );
}).listen(wantsKey ? 11435 : 11434, "127.0.0.1");
