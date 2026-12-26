import type { AutomationItem } from "../lib/uiState";

export type AutomationRepeatKey = "daily" | "weekdays" | "weekly" | "hourly" | "biweekly" | "monthly" | "custom";

export interface AutomationRepeatOption {
  key: Exclude<AutomationRepeatKey, "custom">;
  intervalMinutes: number;
  weekdaysOnly: boolean;
}

export const AUTOMATION_REPEAT_OPTIONS: readonly AutomationRepeatOption[] = [
  { key: "daily", intervalMinutes: 1440, weekdaysOnly: false },
  { key: "weekdays", intervalMinutes: 1440, weekdaysOnly: true },
  { key: "weekly", intervalMinutes: 10080, weekdaysOnly: false },
  { key: "hourly", intervalMinutes: 60, weekdaysOnly: false },
  { key: "biweekly", intervalMinutes: 20160, weekdaysOnly: false },
  { key: "monthly", intervalMinutes: 43200, weekdaysOnly: false },
];

export function automationRepeatKeyFor(
  item: Pick<AutomationItem, "intervalMinutes" | "weekdaysOnly">,
): AutomationRepeatKey {
  if (item.intervalMinutes === 1440) return item.weekdaysOnly ? "weekdays" : "daily";
  if (item.intervalMinutes === 10080) return "weekly";
  if (item.intervalMinutes === 60) return "hourly";
  if (item.intervalMinutes === 20160) return "biweekly";
  if (item.intervalMinutes === 43200) return "monthly";
  return "custom";
}

export function automationScheduleFor(key: AutomationRepeatKey): AutomationRepeatOption | null {
  return AUTOMATION_REPEAT_OPTIONS.find((option) => option.key === key) ?? null;
}

export function isValidAutomationTime(value: string): boolean {
  return /^([01]\d|2[0-3]):[0-5]\d$/.test(value.trim());
}

export function automationNameFor(name: string, prompt: string, fallback: string): string {
  let result = name.trim();
  if (!result) {
    result = prompt.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? "";
  }
  if (!result) result = fallback;
  return result.length > 80 ? result.slice(0, 80) : result;
}

export function computeNextAutomationRun(
  intervalMinutes: number,
  timeOfDay: string,
  now = new Date(),
): string {
  if ((intervalMinutes === 1440 || intervalMinutes === 10080) && isValidAutomationTime(timeOfDay)) {
    const [hours, minutes] = timeOfDay.trim().split(":").map(Number);
    const candidate = new Date(now);
    candidate.setHours(hours, minutes, 0, 0);
    candidate.setDate(candidate.getDate() + (intervalMinutes === 10080 ? 7 : 1));
    return candidate.toISOString();
  }
  const minutes = Number.isFinite(intervalMinutes) ? Math.max(1, intervalMinutes) : 60;
  return new Date(now.getTime() + minutes * 60_000).toISOString();
}