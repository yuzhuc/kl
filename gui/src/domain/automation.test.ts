import { describe, expect, it } from "vitest";
import {
  automationNameFor, automationRepeatKeyFor, automationScheduleFor, computeNextAutomationRun, isValidAutomationTime,
} from "./automation";

describe("automation schedule", () => {
  it("maps stored intervals to the repeat choices used by the dialog", () => {
    expect(automationRepeatKeyFor({ intervalMinutes: 1440, weekdaysOnly: false })).toBe("daily");
    expect(automationRepeatKeyFor({ intervalMinutes: 1440, weekdaysOnly: true })).toBe("weekdays");
    expect(automationRepeatKeyFor({ intervalMinutes: 10080, weekdaysOnly: false })).toBe("weekly");
    expect(automationRepeatKeyFor({ intervalMinutes: 60, weekdaysOnly: false })).toBe("hourly");
    expect(automationRepeatKeyFor({ intervalMinutes: 20160, weekdaysOnly: false })).toBe("biweekly");
    expect(automationRepeatKeyFor({ intervalMinutes: 43200, weekdaysOnly: false })).toBe("monthly");
    expect(automationRepeatKeyFor({ intervalMinutes: 90, weekdaysOnly: false })).toBe("custom");
    expect(automationScheduleFor("weekly")).toMatchObject({ intervalMinutes: 10080, weekdaysOnly: false });
    expect(automationScheduleFor("custom")).toBeNull();
  });

  it("derives a bounded name from the first non-empty prompt line", () => {
    expect(automationNameFor("模板", "ignored", "新自动化")).toBe("模板");
    expect(automationNameFor("", "\n  第一行任务  \n第二行", "新自动化")).toBe("第一行任务");
    expect(automationNameFor("", "", "新自动化")).toBe("新自动化");
    expect(automationNameFor("x".repeat(100), "", "新自动化")).toHaveLength(80);
  });

  it("accepts only 24-hour HH:mm values", () => {
    expect(isValidAutomationTime("00:00")).toBe(true);
    expect(isValidAutomationTime("23:59")).toBe(true);
    expect(isValidAutomationTime("9:00")).toBe(false);
    expect(isValidAutomationTime("24:00")).toBe(false);
  });

  it("computes daily and weekly runs in local time", () => {
    const now = new Date(2026, 11, 19, 8, 30, 0, 0);
    const daily = new Date(computeNextAutomationRun(1440, "09:00", now));
    expect([daily.getDate(), daily.getHours(), daily.getMinutes()]).toEqual([20, 9, 0]);
    const weekly = new Date(computeNextAutomationRun(10080, "09:00", now));
    expect([weekly.getDate(), weekly.getHours(), weekly.getMinutes()]).toEqual([26, 9, 0]);
    const hourly = new Date(computeNextAutomationRun(60, "09:00", now));
    expect(hourly.getTime() - now.getTime()).toBe(60 * 60_000);
  });
});