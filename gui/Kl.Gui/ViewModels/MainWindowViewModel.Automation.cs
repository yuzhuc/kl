using System;
using System.Collections.ObjectModel;
using System.Threading.Tasks;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    public static readonly IReadOnlyList<AutomationTemplate> AutomationTemplates =
    [
        new("📚", "推荐一本书", "每月根据我的喜好，为我挑选三本书。"),
        new("📅", "筹备生日礼物", "提前几周帮我安排礼物和庆祝活动。"),
        new("🎉", "帮我安排周末", "每周四给我推荐本地周末活动。"),
        new("📓", "安排工作日晚餐", "每周帮我安排五顿晚餐，并列出食材采购清单。"),
        new("📖", "寻找周末读物", "每周六给我发送一篇值得一读的文章。"),
        new("🎬", "看点什么", "每周五晚上为我挑选三部电影或剧集。"),
        new("🎨", "学习一门语言", "每天给我发送一节适合当前水平的课程，每节不超过 10 分钟。"),
        new("💰", "创建预算", "每月给我发送一份新的空白预算模板。"),
    ];

    private bool _isAutomationSidebarSearchVisible;

    public bool IsAutomationSidebarSearchVisible
    {
        get => _isAutomationSidebarSearchVisible;
        set => SetProperty(ref _isAutomationSidebarSearchVisible, value);
    }

    public void ToggleAutomationSidebarSearch() =>
        IsAutomationSidebarSearchVisible = !IsAutomationSidebarSearchVisible;

    private AutomationItemViewModel? _selectedAutomation;

    public AutomationItemViewModel? SelectedAutomation
    {
        get => _selectedAutomation;
        private set => SetProperty(ref _selectedAutomation, value);
    }

    public bool ShowAutomationDetail => SelectedAutomation is not null;

    public void SelectAutomation(AutomationItemViewModel? automation)
    {
        foreach (var item in Automations)
        {
            item.IsSelected = ReferenceEquals(item, automation);
        }

        SelectedAutomation = automation;
        OnPropertyChanged(nameof(ShowAutomationDetail));
    }

    public void SelectFirstAutomation()
    {
        SelectAutomation(Automations.FirstOrDefault(item => item.IsVisible));
    }

    public async Task RunAutomationAsync(AutomationItemViewModel automation)
    {
        if (automation.IsRunning)
        {
            return;
        }

        automation.IsRunning = true;
        automation.State.LastStatus = "running";
        automation.NotifyStateChanged();
        try
        {
            var result = await _core.RunEphemeralTurnAsync(
                _activeWorkspace.Path,
                automation.Prompt,
                CancellationToken.None).ConfigureAwait(true);
            if (string.IsNullOrWhiteSpace(result))
            {
                throw new InvalidOperationException(Loc.T("模型没有返回可保存的正文结果。"));
            }
            automation.State.LastResult = result.Length > 12000 ? result[..12000] : result;
            automation.State.LastStatus = "completed";
        }
        catch (Exception error)
        {
            automation.State.LastResult = error.Message;
            automation.State.LastStatus = "failed";
        }
        finally
        {
            var now = DateTimeOffset.Now;
            automation.State.LastRunAt = now;
            automation.State.NextRunAt = automation.State.IsEnabled
                ? ComputeNextRun(automation.State, now)
                : null;
            automation.IsRunning = false;
            automation.NotifyStateChanged();
            SaveState();
            OnPropertyChanged(nameof(AutomationPageSummary));
            if (_state.AutomationNotifications && automation.State.Notify != "muted")
            {
                RequestAttention(AttentionKind.Automation);
            }
        }
    }

    public async Task RunDueAutomationsAsync(DateTimeOffset? nowValue = null)
    {
        if (_automationSchedulerBusy)
        {
            return;
        }

        _automationSchedulerBusy = true;
        try
        {
            var now = nowValue ?? DateTimeOffset.Now;
            var weekend = now.DayOfWeek is DayOfWeek.Saturday or DayOfWeek.Sunday;
            var due = Automations
                .Where(item => item.IsEnabled && item.State.NextRunAt is { } next && next <= now
                    && (!item.State.WeekdaysOnly || !weekend))
                .ToList();
            foreach (var automation in due)
            {
                await RunAutomationAsync(automation);
            }
        }
        finally
        {
            _automationSchedulerBusy = false;
        }
    }

    private void BuildAutomationItems()
    {
        Automations.Clear();
        foreach (var automation in _state.Automations.OrderByDescending(item => item.CreatedAt))
        {
            Automations.Add(new AutomationItemViewModel(automation));
        }
        NotifyAutomationCollectionChanged();
    }

    private void NotifyAutomationCollectionChanged()
    {
        ApplyAutomationFilter();
        if (SelectedAutomation is not null && !Automations.Contains(SelectedAutomation))
        {
            SelectAutomation(null);
        }
        OnPropertyChanged(nameof(HasAutomations));
        OnPropertyChanged(nameof(AutomationPageSummary));
        OnPropertyChanged(nameof(AutomationEmptyTitle));
        OnPropertyChanged(nameof(AutomationEmptyDescription));
    }

    internal static DateTimeOffset ComputeNextRun(AutomationState state, DateTimeOffset now)
    {
        if ((state.IntervalMinutes == 1440 || state.IntervalMinutes == 10080)
            && TimeSpan.TryParse(state.TimeOfDay, out var time))
        {
            var days = state.IntervalMinutes == 10080 ? 7 : 1;
            var candidate = new DateTimeOffset(now.Year, now.Month, now.Day,
                time.Hours, time.Minutes, 0, now.Offset).AddDays(days);
            return candidate;
        }

        return now.AddMinutes(state.IntervalMinutes);
    }

    private void ApplyAutomationFilter()
    {
        var query = AutomationSearch.Trim();
        foreach (var automation in Automations)
        {
            var matchesFilter = _automationFilter switch
            {
                AutomationFilter.Active => automation.IsEnabled,
                AutomationFilter.Ended => !automation.IsEnabled,
                _ => true
            };
            automation.IsVisible = matchesFilter && automation.Matches(query);
        }
        OnPropertyChanged(nameof(ShowNoAutomations));
        OnPropertyChanged(nameof(AutomationEmptyTitle));
        OnPropertyChanged(nameof(AutomationEmptyDescription));
    }
}
