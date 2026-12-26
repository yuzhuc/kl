import type { ModelRow } from "../lib/model";

export const FALLBACK_COMPOSER_EFFORTS = ["default", "low", "medium", "high"] as const;

function normalize(value: string | undefined): string {
  return (value ?? "").trim().toLowerCase();
}

export function effortRank(id: string): number {
  switch (normalize(id)) {
    case "none": return 0;
    case "minimal": return 1;
    case "low": return 2;
    case "medium": return 3;
    case "high": return 4;
    case "xhigh": return 5;
    case "max": return 6;
    case "ultra": return 7;
    default: return -1;
  }
}

/** Matches Avalonia's ResolveComposerEfforts: saved wins, then model default, then nearest lower tier. */
export function resolveComposerEfforts(
  supported: readonly string[] | undefined,
  modelDefault: string | undefined,
  saved: string | undefined,
): { ids: string[]; current: string } {
  const source = supported && supported.length > 0 ? supported : FALLBACK_COMPOSER_EFFORTS;
  const ids = [...new Set(source.map(normalize).filter(Boolean))];
  if (ids.length === 0) ids.push(...FALLBACK_COMPOSER_EFFORTS);

  const savedId = normalize(saved);
  if (savedId && ids.includes(savedId)) return { ids, current: savedId };

  const defaultId = normalize(modelDefault);
  if (defaultId && defaultId !== "default" && ids.includes(defaultId)) {
    return { ids, current: defaultId };
  }

  const desired = savedId || defaultId;
  const desiredRank = effortRank(desired);
  if (desiredRank >= 0) {
    let lower = "";
    let lowerRank = -1;
    for (const id of ids) {
      const rank = effortRank(id);
      if (rank >= 0 && rank < desiredRank && rank > lowerRank) {
        lower = id;
        lowerRank = rank;
      }
    }
    if (lower) return { ids, current: lower };
  }
  return { ids, current: ids[0] };
}

export function effortStateValue(effort: string): string {
  return effort === "default" ? "" : effort;
}

export function effortAtFraction(efforts: readonly string[], fraction: number): string {
  if (efforts.length === 0) return "default";
  const index = Math.max(0, Math.min(efforts.length - 1, Math.round(fraction * (efforts.length - 1))));
  return efforts[index];
}

export function modelChoiceId(model: Pick<ModelRow, "provider" | "model">): string {
  return `${model.provider}/${model.model}`;
}

export interface ComposerModelOption {
  id: string;
  label: string;
  provider: string;
  model: string;
}

function prettify(value: string): string {
  return value
    .replace(/[-_]+/g, " ")
    .replace(/\b\w/g, (letter) => letter.toUpperCase())
    .trim();
}

export function formatModelLabel(provider: string, model: string): string {
  const normalizedProvider = prettify(provider);
  const normalizedModel = prettify(model);
  if (!normalizedProvider) return normalizedModel;
  if (!normalizedModel) return normalizedProvider;
  return normalizedModel.toLowerCase().startsWith(provider.toLowerCase())
    ? normalizedModel
    : `${normalizedProvider} ${normalizedModel}`;
}

export function composerModelOptions(models: ModelRow[]): ComposerModelOption[] {
  return models
    .filter((item) => item.enabled !== false && item.provider && item.model)
    .map((item) => {
      const name = (item.name || item.model).trim();
      return {
        id: modelChoiceId(item),
        label: formatModelLabel(item.provider, name),
        provider: item.provider,
        model: item.model,
      };
    });
}

/** Matches Avalonia's ProviderModelLabel fallback order for a draft composer. */
export function resolveComposerModelLabel(
  models: ModelRow[],
  choice: string,
  fallbackModel: string,
  fallbackLabel: string,
): string {
  const option = composerModelOptions(models).find((item) => item.id.toLowerCase() === choice.toLowerCase());
  if (option) return option.label;

  const selected = selectedComposerModel(models, choice);
  if (selected) return formatModelLabel(selected.provider, selected.model);

  const trimmedChoice = choice.trim();
  if (trimmedChoice) {
    const slash = trimmedChoice.indexOf("/");
    if (slash > 0 && slash < trimmedChoice.length - 1) {
      return formatModelLabel(trimmedChoice.slice(0, slash), trimmedChoice.slice(slash + 1));
    }
    return trimmedChoice;
  }

  return fallbackModel.trim() || fallbackLabel;
}

export function selectedComposerModel(models: ModelRow[], choice: string): ModelRow | undefined {
  return models.find((item) => modelChoiceId(item) === choice)
    ?? models.find((item) => modelChoiceId(item).toLowerCase() === choice.toLowerCase());
}
