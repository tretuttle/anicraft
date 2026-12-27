// Starts the editor: init() loads anicraft_bg.wasm and runs the program's main (src/web.rs).
import init from "./anicraft.js";

init().catch((e) => {
  console.error(e);
  const message = document.getElementById("anicraft_loading");
  if (message) message.textContent = `The studio could not start in this browser: ${e}`;
});
