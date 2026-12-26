import type { KeyboardEventHandler } from "react";
import Icon from "./Icon";

interface SearchFieldProps {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  className?: string;
  id?: string;
  clearLabel?: string;
  onKeyDown?: KeyboardEventHandler<HTMLInputElement>;
}

export default function SearchField({
  value,
  onChange,
  placeholder,
  className,
  id,
  clearLabel,
  onKeyDown,
}: SearchFieldProps) {
  return (
    <div className={"search-field" + (className ? ` ${className}` : "")}>
      <Icon name="search" size={13} />
      <input
        id={id}
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape" && value) {
            event.stopPropagation();
            onChange("");
            return;
          }
          onKeyDown?.(event);
        }}
      />
      {value && (
        <button
          type="button"
          className="search-clear"
          title={clearLabel}
          aria-label={clearLabel}
          onClick={() => onChange("")}
        >
          <Icon name="x" size={10} />
        </button>
      )}
    </div>
  );
}
