import { useEffect, useState, type ComponentProps } from "react";
import { Eye, EyeOff } from "lucide-react";

export function PasswordInput(props: ComponentProps<"input">) {
  const [show, setShow] = useState(false);
  // Forms disable their fields while submitting, so hide the value again.
  useEffect(() => {
    if (props.disabled) setShow(false);
  }, [props.disabled]);
  return (
    <span className="password">
      <input
        spellCheck={false}
        autoCapitalize="none"
        {...props}
        type={show ? "text" : "password"}
      />
      <button
        type="button"
        aria-label="Show value"
        aria-pressed={show}
        disabled={props.disabled}
        onClick={() => setShow(!show)}
      >
        {show ? <EyeOff /> : <Eye />}
      </button>
    </span>
  );
}
