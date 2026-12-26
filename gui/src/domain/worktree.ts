function isAsciiLetterOrDigit(character: string): boolean {
  return /^[A-Za-z0-9]$/.test(character);
}

export function isValidWorktreeName(name: string): boolean {
  const value = name.trim();
  return value.length > 0
    && value !== "."
    && value !== ".."
    && [...value].every((character) => isAsciiLetterOrDigit(character) || character === "." || character === "_" || character === "-");
}

export function isValidBranchPrefix(prefix: string): boolean {
  const value = prefix.trim();
  return value.length <= 64
    && !value.includes("..")
    && !value.startsWith("/")
    && !value.startsWith(".")
    && !value.startsWith("-")
    && [...value].every((character) => isAsciiLetterOrDigit(character) || character === "/" || character === "-" || character === "_" || character === ".");
}

function cleanPath(path: string): string {
  return path.trim().replace(/[\\/]+$/, "");
}

export function resolveWorktreeRoot(workspace: string, configuredRoot: string, home: string): string {
  const currentWorkspace = cleanPath(workspace);
  const configured = configuredRoot.trim();
  let root = configured || (currentWorkspace ? `${currentWorkspace}/.kl/worktrees` : "");
  if (!root) return "";
  if (root === "~") {
    root = cleanPath(home);
  } else if (root.startsWith("~/") || root.startsWith("~\\")) {
    root = `${cleanPath(home)}/${root.slice(2)}`;
  } else {
    root = root.replace(/%USERPROFILE%/gi, cleanPath(home));
  }
  return cleanPath(root);
}

export function worktreeTargetPath(workspace: string, configuredRoot: string, name: string, home: string): string {
  const root = resolveWorktreeRoot(workspace, configuredRoot, home);
  if (!root || !name.trim()) return root;
  const separator = root.includes("\\") && !root.includes("/") ? "\\" : "/";
  return `${root}${separator}${name.trim()}`;
}
