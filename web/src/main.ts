import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";
import { preferences } from "./lib/prefs.svelte";

const target = document.getElementById("app");
if (target) {
  if (await preferences.start()) mount(App, { target });
  // Without any language to say it.
  else target.textContent = "MidiWeaver does not answer. Please load this page again.";
}
