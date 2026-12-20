import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui/button";

export type Desktop = {
  shortcut: string;
  registered: boolean;
  timeout: number;
  startup: boolean;
  embedded: boolean;
};

export function DesktopSettings({
  prefs,
  update,
}: {
  prefs: Desktop;
  update: (value: Desktop) => void;
}) {
  const [binding, setBinding] = useState(prefs.shortcut);
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);
  useEffect(() => setBinding(prefs.shortcut), [prefs.shortcut]);
  const mod = binding.slice(0, -2),
    letter = binding.slice(-1);
  async function save(
    command: string,
    args: Record<string, string | number | boolean>,
  ) {
    setPending(true);
    setMessage("");
    try {
      await invoke(command, args);
      update(await invoke<Desktop>("desktop_settings"));
      setMessage("Saved");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setPending(false);
    }
  }
  return (
    <div className="settings desktop">
      <label>
        Clear clipboard
        <select
          value={prefs.timeout}
          disabled={pending}
          onChange={(e) => save("save_timeout", { timeout: +e.target.value })}
        >
          {[5, 15, 30, 60, 120].map((n) => (
            <option key={n} value={n}>
              {n} seconds
            </option>
          ))}
        </select>
      </label>
      <label>
        Start in tray at sign-in
        <input
          type="checkbox"
          role="switch"
          checked={prefs.startup}
          disabled={!prefs.embedded || pending}
          onChange={(e) =>
            save("set_startup_enabled", { enabled: e.target.checked })
          }
        />
      </label>
      {!prefs.embedded && (
        <small>Open the standalone build to manage startup.</small>
      )}
      <div className="binding">
        <strong>Quick Authenticator</strong>
        <small>
          {prefs.registered
            ? "Current shortcut · " + prefs.shortcut
            : "Shortcut unavailable. Choose another or retry."}
        </small>
        <div className="flex gap-2 items-center">
          <select
            aria-label="Shortcut modifiers"
            value={mod}
            onChange={(e) => setBinding(e.target.value + "+" + letter)}
          >
            {["Ctrl+Shift", "Ctrl+Alt", "Alt+Shift"].map((k) => (
              <option key={k}>{k}</option>
            ))}
          </select>
          +
          <select
            aria-label="Shortcut key"
            value={letter}
            onChange={(e) => setBinding(mod + "+" + e.target.value)}
          >
            {Array.from("ABCDEFGHIJKLMNOPQRSTUVWXYZ").map((k) => (
              <option key={k}>{k}</option>
            ))}
          </select>
          <Button
            className="primary ml-auto"
            disabled={pending}
            onClick={() => save("save_shortcut", { shortcut: binding })}
          >
            Apply
          </Button>
        </div>
        {message && <small role="status">{message}</small>}
      </div>
    </div>
  );
}
