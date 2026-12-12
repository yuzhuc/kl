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
        new("📘", "推荐一本书", "每月根据我的喜好，为我挑选三本书。"),
        new("🎬", "看点什么", "每周五晚上为我挑选三部电影或剧集。"),
        new("🗺️", "学习一门语言", "每天给我发送一节适合当前水平的课程，每节不超过 10 分钟。"),
        new("🎉", "帮我安排周末", "每周四给我推荐本地周末活动。"),
        new("📗", "创建预算", "每月给我发送一份新的空白预算模板。"),
        new("⬜", "穿搭灵感", "每天根据天气，从我的衣物中挑选合适的穿搭。"),
        new("🏋️", "制定锻炼计划", "结合我的目标和日程安排一周的锻炼计划。"),
        new("🎁", "筹备生日礼物", "提前几周帮我安排礼物和庆祝活动。"),
        new("📰", "新闻动态", "每天给我发送一份新闻汇总，涵盖我关注的话题。"),
        new("🥘", "安排工作日晚餐", "每周帮我安排五顿晚餐，并列出食材采购清单。"),
        new("🧹", "整理我的家", "每周六为我推荐一项 15 分钟内可以完成的家务。"),
        new("📖", "寻找周末读物", "每周六给我发送一篇值得一读的文章。"),
        new("🔍", "查找最新研究", "每周五给我发送我关注话题的最新研究。"),
        new("🎟️", "查找音乐演出", "每周帮我查找符合我喜好的新音乐演出。"),
        new("☀️", "根据天气安排活动", "每天早上为我提供未来三天的天气预报。"),
        new("🎫", "查找优惠", "每周帮我查找我喜欢的店铺的优惠券。"),
        new("🛰️", "追踪行业动态", "每周解读我所在行业的最新变化。"),
        new("💼", "找工作", "每周一和周四给我发送适合我的最新职位。"),
        new("🔔", "关注话题", "我关注的话题有重大变化时，及时提醒我。"),
        new("📄", "追踪公司动态", "每天查看我公司的最新消息，并标记重要新闻。"),
        new("📊", "对比产品", "每周查看我的商品备选清单，并标记重要变化。"),
        new("🏷️", "价格提醒", "每天查看我关注的商品价格，并在降价时提醒我。"),
        new("📧", "查看工作邮件", "每个工作日开始时，帮我梳理紧急邮件、待回复的消息和接下来要做的事。"),
        new("👾", "跟踪免费试用", "在试用结束前，留给我两天时间决定是否继续使用这项服务。"),
        new("📝", "求职申请", "每周汇总求职申请进展、面试日期和跟进事项。"),
        new("🚀", "跟踪我的竞争对手", "有重要发布或变动时提醒我。"),
        new("🎫", "查找优惠", "每天搜索我的收件箱，找出划算的优惠，说明可省金额及附加条件。"),
        new("📦", "追踪包裹", "每天查看我的收件箱，了解配送动态、退货截止日期和续订信息。"),
        new("📅", "跟踪截止日期", "每周帮我梳理临近的截止日期，并列出需要准备的事项。"),
        new("📋", "家庭待办", "每周日将截止日期、待回复事项和家庭待办事项汇总成一份清单。"),
        new("🎂", "记住生日", "在生日到来前提醒我，好让我有时间挑选礼物、做好安排。"),
        new("📚", "清理电子邮箱", "每周归档不需要的邮件，保留重要邮件。"),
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
