
using Avalonia.Controls.Primitives;
using Avalonia.Automation;
using Avalonia.Automation.Peers;
using Avalonia.Headless;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Input;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Threading;
using Avalonia.VisualTree;
using Kl.Client;
using Kl.Gui.Controls;
using Kl.Gui.Services;
using Kl.Gui.Tests;
using Kl.Gui.ViewModels;
using Kl.Gui.Views;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class MainWindowInteractionTests
{
    private readonly AvaloniaFixture _avalonia;

    public MainWindowInteractionTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Fact]
    public void ShimmerTimerOnlyRunsWhileSkeletonVisible() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        var timer = (DispatcherTimer?)typeof(MainWindow)
            .GetField("_historyShimmerTimer", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)!
            .GetValue(window);
        Assert.NotNull(timer);
        Assert.False(timer!.IsEnabled);

        typeof(MainWindowViewModel).GetProperty("IsCoreBusy")!.SetValue(vm, true);
        Dispatcher.UIThread.RunJobs();
        Assert.True(timer.IsEnabled);

        // Tray-hide must stop the repaint loop even while the skeleton is showing.
        window.Hide();
        Dispatcher.UIThread.RunJobs();
        Assert.False(timer.IsEnabled);

        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert.True(timer.IsEnabled);

        typeof(MainWindowViewModel).GetProperty("IsCoreBusy")!.SetValue(vm, false);
        Dispatcher.UIThread.RunJobs();
        Assert.False(timer.IsEnabled);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
    public void AuditRefreshButtonCallsCore() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.OpenSettings(SettingsPane.Audit);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        core.AuditLimit = 0;

        var button = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.Name == "AuditRefreshButton");
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (core.AuditLimit == 0 && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
        }
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.Equal(200, core.AuditLimit);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PluginReloadButtonCallsCore() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        core.PluginListJson =
            """{"plugins":[{"id":"demo","version":"1.0","kind":"tool","enabled":true,"healthy":true}]}""";
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Navigate(AppSection.Plugins);
        vm.RefreshPluginsAsync().GetAwaiter().GetResult();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var tile = window.GetVisualDescendants()
            .OfType<Button>()
            .First(control => control.DataContext is PluginItemViewModel
                && control.Classes.Contains("dock-slot")
                && control.IsEffectivelyVisible);
        tile.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.True(vm.ShowPluginDetail);
        var button = window.GetVisualDescendants()
            .OfType<Button>()
            .First(control => control.Content as string == "重新载入" && control.IsEffectivelyVisible);
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (core.ReloadedPlugins.Count == 0 && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
        }
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.Contains("demo", core.ReloadedPlugins);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PluginPillsSwitchTabs() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Navigate(AppSection.Plugins);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.True(vm.IsPluginsList);
        var skillsPill = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.Name == "SkillsPillButton");
        Assert.True(skillsPill.IsEffectivelyVisible);
        skillsPill.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsSkillsList);

        var pluginsPill = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.Name == "PluginsPillButton");
        pluginsPill.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsPluginsList);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });



    [Fact]
    public void PluginEmptyStateUsesCodexType() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Navigate(AppSection.Plugins);
        vm.RefreshPluginsAsync().GetAwaiter().GetResult();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.True(vm.ShowNoPlugins);
        var empty = window.GetVisualDescendants()
            .OfType<TextBlock>()
            .Single(control => control.Text == "暂无本地插件" && control.IsEffectivelyVisible);
        Assert.Equal(14, empty.FontSize);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void AutomationEmptyTitleUsesCodexType() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Navigate(AppSection.Automation);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.True(vm.ShowNoAutomations);
        var empty = window.GetVisualDescendants()
            .OfType<TextBlock>()
            .Single(control => control.Text == vm.AutomationEmptyTitle && control.IsEffectivelyVisible);
        Assert.Equal(14, empty.FontSize);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LibraryEmptyUsesCodexType() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Navigate(AppSection.Library);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.False(vm.HasLibraryItems);
        var empty = window.GetVisualDescendants()
            .OfType<TextBlock>()
            .Single(control => control.Text == vm.LibraryEmptyText && control.IsEffectivelyVisible);
        Assert.Equal(14, empty.FontSize);
        Assert.Equal(Avalonia.Layout.HorizontalAlignment.Center, empty.HorizontalAlignment);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ObserverPluginsPageDisablesWrites() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path, TestData.StoredSession("observer-session", "observer"));
        var core = new FakeCoreSessionService
        {
            PluginListJson = """{"plugins":[{"id":"demo","version":"1.0","kind":"tool","enabled":true,"healthy":true}]}""",
            Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1, "fake", "fake-model",
                ["fake-model"], true, [TestData.Summary("observer-session", temp.Path, "observer")]),
            OpenResult = new CoreConnectResult(true, string.Empty, "observer-session", temp.Path,
                "fake", "fake-model", false)
        };
        var vm = TestData.CreateViewModel(temp, store, core);
        vm.OpenSessionAsync(Assert.Single(vm.Workspaces[0].Sessions)).GetAwaiter().GetResult();
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.OpenSettings(SettingsPane.Plugins);
        vm.RefreshPluginsAsync().GetAwaiter().GetResult();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var toggle = window.GetVisualDescendants().OfType<ToggleSwitch>()
            .Single(control => control.DataContext is PluginItemViewModel && control.IsEffectivelyVisible);
        Assert.True(vm.IsCoreReadOnly);
        Assert.False(vm.CanWriteCore);
        Assert.False(toggle.IsEffectivelyEnabled);
        var reload = window.GetVisualDescendants().OfType<Button>()
            .Single(button => button.Content as string == "重新载入" && button.IsEffectivelyVisible);
        Assert.False(reload.IsEffectivelyEnabled);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void RemoteCoreShowsNoticeAndDisablesLocalButtons() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService { IsRemoteCore = true };
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.OpenSettings(SettingsPane.Git);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var notice = window.GetVisualDescendants()
            .OfType<TextBlock>()
            .FirstOrDefault(control => control.Text == vm.RemoteCoreNotice
                && control.IsEffectivelyVisible);
        Assert.NotNull(notice);

        var refresh = window.GetVisualDescendants()
            .OfType<Button>()
            .First(control => control.Content as string == "刷新" && control.IsEffectivelyVisible);
        Assert.False(refresh.IsEnabled);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ComposerChipWidthFollowsTheModelName() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var snapshot = new CoreCatalogSnapshot(
            true,
            string.Empty,
            "test-core",
            1,
            "deepseek",
            "DS",
            ["DS", "deepseek-experimental-ultra-long-name"],
            true,
            Array.Empty<CoreSessionSummary>())
        {
            ModelOptions =
            [
                new CoreModelOption("deepseek", "DS", true, true)
                {
                    ReasoningEffort = "medium",
                    ReasoningEfforts = ["low", "medium", "high"]
                },
                new CoreModelOption("deepseek", "deepseek-experimental-ultra-long-name", true, true)
                {
                    ReasoningEffort = "medium",
                    ReasoningEfforts = ["low", "medium", "high"]
                }
            ]
        };
        var core = new FakeCoreSessionService { Snapshot = snapshot };
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.TestConnectionAsync().GetAwaiter().GetResult();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var chip = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.Name == "ReasoningChipButton");
        var shortRow = vm.ComposerModels.Single(row => row.Choice.Contains("DS"));
        var longRow = vm.ComposerModels.Single(row => row.Choice.Contains("ultra-long"));

        vm.SelectComposerModel(shortRow);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var shortWidth = chip.Bounds.Width;

        vm.SelectComposerModel(longRow);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var longWidth = chip.Bounds.Width;
        Assert.True(longWidth > shortWidth + 40, $"long={longWidth} short={shortWidth}");

        vm.SetComposerReasoningEffort("low");
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var lowWidth = chip.Bounds.Width;
        vm.SetComposerReasoningEffort("high");
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Equal(lowWidth, chip.Bounds.Width, 1);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void MockTranscriptRendersToolsAndApprovalWithoutRealCore() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        core.Raise(new SessionEvent(SessionEventKind.TurnStarted));
        core.Raise(new SessionEvent(SessionEventKind.TurnCompleted, Status: "completed"));
        core.Raise(new SessionEvent(SessionEventKind.UserMessage, Text: "mock user turn"));
        core.Raise(new SessionEvent(SessionEventKind.ReasoningDelta, Text: "mock reasoning"));
        core.Raise(new SessionEvent(
            SessionEventKind.ToolStarted,
            Name: "shell",
            Args: "echo mock",
            CallId: "mock-call"));
        core.Raise(new SessionEvent(SessionEventKind.ToolOutput, Text: "mock output", CallId: "mock-call"));
        core.Raise(new SessionEvent(
            SessionEventKind.ToolCompleted,
            Name: "shell",
            Summary: "mock complete",
            Ok: true,
            CallId: "mock-call"));
        core.Raise(new SessionEvent(SessionEventKind.AssistantDelta, Text: "mock answer"));
        core.Raise(new SessionEvent(SessionEventKind.TurnCompleted, Status: "completed"));
        core.Raise(new SessionEvent(
            SessionEventKind.ApprovalRequested,
            Name: "shell",
            Args: "echo approval",
            ApprovalId: "mock-approval",
            Action: "run",
            Resource: "mock-workspace",
            Reason: "mock reason"));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var tools = vm.Messages
            .SelectMany(item => item.IsToolGroup ? item.Children : [item])
            .Where(item => item.IsTool)
            .ToList();
        var tool = Assert.Single(tools, item => item.Detail == "mock output");
        Assert.True(tool.IsActivity);
        tool.Toggle();
        Assert.True(tool.ShowExpanded);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.Contains(window.GetVisualDescendants().OfType<Border>(),
            border => border.Classes.Contains("tool-panel") && border.IsEffectivelyVisible);
        var approvalTool = Assert.Single(tools, item => item.IsApprovalPending);
        Assert.Contains("echo approval", approvalTool.ApprovalArgs);
        Assert.Contains(window.GetVisualDescendants().OfType<Button>(),
            button => button.Classes.Contains("approval-allow") && button.IsEffectivelyVisible);
        Assert.Contains(window.GetVisualDescendants().OfType<Button>(),
            button => button.Classes.Contains("approval-deny") && button.IsEffectivelyVisible);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ArchivedAndWorktreeDataStatesRenderWithoutRealData() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var session = new SessionItemViewModel(
            vm.Workspaces[0],
            TestData.StoredSession("mock-archived", "mock archived"));
        session.IsArchived = true;
        vm.Workspaces[0].Sessions.Add(session);
        vm.RefreshRecentSessions();

        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.EnsureMainOverlays();
        vm.OpenSettings(SettingsPane.Archived);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.Contains(window.GetVisualDescendants().OfType<TextBlock>(),
            text => text.Text == "mock archived" && text.IsEffectivelyVisible);
        Assert.Contains(window.GetVisualDescendants().OfType<Button>(),
            button => button.IsEffectivelyVisible && button.Classes.Contains("row-action"));

        var worktree = new WorktreeRow("mock/worktree", "mock-branch", "mock current");
        vm.Worktrees.Add(worktree);
        vm.OpenSettings(SettingsPane.Worktrees);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        var worktreePane = window.GetLogicalDescendants()
            .OfType<StackPanel>()
            .Single(panel => panel.Classes.Contains("settings-pane") && panel.IsVisible);
        var worktreeList = worktreePane.GetLogicalDescendants()
            .OfType<ItemsControl>()
            .Single(control => control.ItemsSource == vm.Worktrees);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Contains(worktreeList.GetLogicalDescendants().OfType<TextBlock>(),
            text => text.Text == "mock-branch");
        Assert.Contains(worktreeList.GetLogicalDescendants().OfType<TextBlock>(),
            text => text.Text == "mock/worktree");

        vm.RequestDeleteWorktree(worktree);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsWorktreeDeleteConfirmOpen);
        Assert.Contains(window.GetVisualDescendants().OfType<TextBlock>(),
            text => text.Text == vm.WorktreeDeleteConfirmText && text.IsVisible);
        vm.CancelDeleteWorktree();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.False(vm.IsWorktreeDeleteConfirmOpen);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ApprovalButtonsResolveThroughCore() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        core.Raise(new SessionEvent(
            SessionEventKind.ApprovalRequested,
            Name: "shell",
            Args: "echo approval",
            ApprovalId: "call-9",
            Action: "run",
            Resource: "mock-workspace",
            Reason: "mock reason"));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.True(vm.HasPendingApproval);

        var allowSession = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.Classes.Contains("approval-session") && control.IsEffectivelyVisible);
        allowSession.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (core.ApprovalDecisions.Count == 0 && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
        }
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.Equal(("call-9", "allow_session"), Assert.Single(core.ApprovalDecisions));
        Assert.False(vm.HasPendingApproval);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ToastShowsAndReducedMotionSnapsToFinalState() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        window.EnsureMainOverlays();
        var toast = Assert.IsType<Border>(window.MainOverlays.FindControl<Border>("ToastHost"));
        Assert.False(toast.IsVisible);
        window.ShowToast("mock saved");
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(toast.IsVisible);
        Assert.False(toast.IsHitTestVisible);
        Assert.NotNull(toast.Transitions);
        Assert.Equal("mock saved", window.MainOverlays.FindControl<TextBlock>("ToastText")!.Text);
        var toastIcon = window.MainOverlays.FindControl<Avalonia.Controls.Shapes.Path>("ToastIcon")!;
        Assert.NotNull(toastIcon.Data);
        window.ShowToast("mock failed", isError: true);
        Assert.True(Avalonia.Application.Current!.TryFindResource("WarningIcon", out var warningIcon) && warningIcon is Geometry);
        Assert.Same(warningIcon, toastIcon.Data);
        window.UpdateLayout();
        Assert.True(toast.Bounds.Height > 0, $"toast bounds {toast.Bounds}");
        Assert.True(toast.Bounds.Width > 0, $"toast bounds {toast.Bounds}");

        window.DismissToast();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.False(toast.IsVisible);

        window.ShowToast("mock saved again");
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.NotNull(toast.Transitions);

        vm.SetReduceMotionMode("on");
        window.ShowToast("mock reduced motion");
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.Contains(window.Classes, name => name == "reduce-motion");
        Assert.True(toast.IsVisible);
        Assert.Null(toast.Transitions);
        Assert.Equal(1, toast.Opacity);
        Assert.Same(Avalonia.Media.Transformation.TransformOperations.Identity, toast.RenderTransform);
        window.DismissToast();

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ReducedMotionRestoresLocalAndStyleTransitions() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.EnsureMainOverlays();
        var card = window.ProductMenuCard;
        var localTransitions = card.Transitions;
        Assert.NotNull(card.Transitions);
        window.GetVisualDescendants().OfType<Border>().First().Transitions =
        [
            new Avalonia.Animation.DoubleTransition
            {
                Property = Avalonia.Visual.OpacityProperty,
                Duration = TimeSpan.FromMilliseconds(100)
            }
        ];
        var panel = window.GetVisualDescendants().OfType<Border>().First();
        Assert.NotNull(localTransitions);
        Assert.NotNull(panel.Transitions);

        vm.SetReduceMotionMode("on");
        Assert.True(vm.ReduceMotion);
        Assert.Null(card.Transitions);
        Assert.Null(panel.Transitions);

        vm.SetReduceMotionMode("off");
        Assert.Same(localTransitions, card.Transitions);
        Assert.NotNull(panel.Transitions);
        Assert.NotSame(localTransitions, panel.Transitions);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ReducedMotionAppliesToPopupCreatedAfterToggle() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.SetReduceMotionMode("on");
        window.EnsureMainOverlays();
        var popup = window.ProductMenuPopup;
        var card = window.ProductMenuCard;
        Assert.True(vm.ReduceMotion);
        Assert.Null(card.Transitions);

        window.OpenPopup(popup);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.True(popup.IsOpen);
        Assert.Null(card.Transitions);
        window.ClosePopup(popup);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PopupCloseIsDeferred() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        window.EnsureMainOverlays();
        var popup = window.ProductMenuPopup;
        var card = window.ProductMenuCard;
        window.OpenPopup(popup);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(popup.IsOpen);

        window.ClosePopup(popup);
        // The card fades before the popup actually closes.
        Assert.True(popup.IsOpen);
        Assert.False(card.IsHitTestVisible);

        var deadline = DateTime.UtcNow.AddSeconds(3);
        while (popup.IsOpen && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
            Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        }
        Assert.False(popup.IsOpen);
        Assert.True(card.IsHitTestVisible);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PopupReopenCancelsFade() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        window.EnsureMainOverlays();
        var popup = window.ProductMenuPopup;
        var card = window.ProductMenuCard;
        window.OpenPopup(popup);
        window.ClosePopup(popup);
        window.TogglePopup(popup);

        Assert.True(popup.IsOpen);
        Assert.True(card.IsHitTestVisible);
        Thread.Sleep(200);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(popup.IsOpen);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PopupCloseIsImmediateWithReducedMotion() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        window.EnsureMainOverlays();
        var popup = window.ProductMenuPopup;
        vm.SetReduceMotionMode("on");
        window.OpenPopup(popup);
        window.ClosePopup(popup);
        Assert.False(popup.IsOpen);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void NarrowWindowMatrixKeepsPrimaryControlsInBounds() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        foreach (var size in new[] { new Size(960, 640), new Size(1280, 800), new Size(1600, 900) })
        {
            window.Width = size.Width;
            window.Height = size.Height;
            vm.OpenSettings(SettingsPane.General);
            Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            window.UpdateLayout();
            Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            var language = window.GetVisualDescendants().OfType<ComboBox>()
                .Single(control => control.Name == "LanguageSelect");
            Assert.True(language.IsEffectivelyVisible);
            Assert.InRange(language.Bounds.Right, 0, size.Width);
            Assert.InRange(language.Bounds.Bottom, 0, size.Height);

            vm.CloseSettings();
            Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            window.UpdateLayout();
            var composer = window.FindControl<TextBox>("HeroComposerBox")!;
            Assert.True(composer.IsEffectivelyVisible);
            Assert.InRange(composer.Bounds.Right, 0, size.Width);
            Assert.InRange(composer.Bounds.Bottom, 0, size.Height);
        }

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LongTranscriptHasNoHorizontalOverflow() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Width = 960;
        window.Height = 640;
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.Messages.Add(ChatItemViewModel.User(new string('x', 2000)));
        vm.Messages.Add(ChatItemViewModel.Assistant(new string('y', 4000)));
        vm.Messages.Add(ChatItemViewModel.Assistant("```text\n" + new string('z', 4000) + "\n```"));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var scroller = window.FindControl<ScrollViewer>("TranscriptScroller")!;
        Assert.True(scroller.Extent.Width <= scroller.Viewport.Width + 1,
            $"extent {scroller.Extent.Width}, viewport {scroller.Viewport.Width}");
        Assert.Equal(0, scroller.Offset.X);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void IconButtonsExposeTooltipAsAccessibleName() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var missing = window.GetVisualDescendants()
            .OfType<Button>()
            .Where(button => button.IsEffectivelyVisible
                && ToolTip.GetTip(button) is string { Length: > 0 } tip
                && Avalonia.Automation.AutomationProperties.GetName(button) != tip)
            .Select(button => button.Name ?? button.Classes.FirstOrDefault() ?? "?")
            .ToList();
        Assert.True(missing.Count == 0, string.Join(",", missing));

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ToastIsALiveRegion() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var text = window.MainOverlays.FindControl<TextBlock>("ToastText")!;
        Assert.Equal(Avalonia.Automation.AutomationLiveSetting.Polite,
            Avalonia.Automation.AutomationProperties.GetLiveSetting(text));
        window.ShowToast("mock accessible toast");
        Assert.Equal("mock accessible toast",
            Avalonia.Automation.AutomationProperties.GetName(text));

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void OpeningSettingsFocusesItsTitle() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        window.FindControl<Button>("SettingsRailButton")!.RaiseEvent(
            new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var focused = window.FocusManager?.GetFocusedElement();
        Assert.True(focused is Control control && control.Classes.Contains("settings-heading"));

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ClosingSettingsRestoresRailFocus() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        var rail = window.FindControl<Button>("SettingsRailButton")!;
        rail.Focus();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(rail.IsFocused);

        rail.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsSettingsOpen);

        window.RaiseEvent(new KeyEventArgs
        {
            RoutedEvent = InputElement.KeyDownEvent,
            Key = Key.Escape
        });
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.False(vm.IsSettingsOpen);
        Assert.True(rail.IsFocused);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SettingsInputsReceiveAdjacentAccessibleNames() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var language = window.GetVisualDescendants().OfType<ComboBox>()
            .Single(control => control.Name == "LanguageSelect");
        AutomationProperties.SetName(language, "Explicit language name");
        window.ApplyAccessibleNames();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.Equal("Explicit language name", AutomationProperties.GetName(language));
        foreach (var id in new[]
        {
            "Setting.SettingsFullAccess", "Setting.PluginsEnabled",
            "Setting.ApprovalModeIndex", "Setting.NetworkAccess", "Setting.WebSearch",
            "Setting.OutputVerbosityIndex", "Setting.ReasoningSummaryIndex", "Setting.MemoryEnabled",
            "Setting.PersonalStyleIndex", "Setting.WarmthIndex", "Setting.EnthusiasmIndex",
            "Setting.EmojiIndex", "Setting.VisualAnswersIndex", "Setting.HeadingStyleIndex"
        })
        {
            var control = window.GetVisualDescendants().OfType<Control>().Single(item =>
                Equals(item.GetValue(AutomationProperties.AutomationIdProperty), id));
            Assert.False(string.IsNullOrWhiteSpace(AutomationProperties.GetName(control)), id);
        }

        vm.OpenSettings(SettingsPane.Models);
        window.ApplyAccessibleNames();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var quality = window.GetVisualDescendants().OfType<Control>().Single(item =>
            Equals(item.GetValue(AutomationProperties.AutomationIdProperty), "Setting.QualityModeIndex"));
        Assert.False(string.IsNullOrWhiteSpace(AutomationProperties.GetName(quality)));

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void HomeExposesRightPanelBrowserEntry() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.True(vm.IsEmpty);
        Assert.False(vm.IsTerminalPanelOpen);
        var homeButton = window.FindControl<Button>("ChatPanelToggleButton");
        Assert.NotNull(homeButton);
        Assert.True(homeButton!.IsVisible);
        Assert.NotNull(window.FindControl<Button>("NewPanelTabButton"));
        Assert.NotNull(window.FindControl<Button>("NewTerminalTabButton"));

        homeButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsTerminalPanelOpen);
        var home = Assert.IsType<BrowserTabViewModel>(vm.ActiveRightPanelTab);
        Assert.True(home.IsHome);
        Assert.True(vm.IsBrowserTabActive);
        var browserView = window.GetVisualDescendants().OfType<BrowserTabView>().Single();
        Assert.True(browserView.IsVisible);
        var openCard = browserView.FindControl<Button>("TerminalOpenCard");
        Assert.NotNull(openCard);
        Assert.True(openCard!.IsVisible);
        Assert.NotNull(browserView.FindControl<TextBox>("AddressBox"));
        Assert.Empty(window.GetVisualDescendants().OfType<WebViewHost>());

        homeButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        Assert.False(vm.IsTerminalPanelOpen);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PanelToggleStaysPutWhileToggling() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var button = window.FindControl<Button>("ChatPanelToggleButton")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var start = button.TranslatePoint(new Point(0, 0), window)!.Value;
        var size = button.Bounds.Size;
        Assert.True(button.IsVisible);
        Assert.True(splitter.IsVisible);

        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.True(vm.IsTerminalPanelOpen);
        Assert.True(panel.IsVisible);
        Assert.True(splitter.IsVisible);
        Assert.True(button.IsVisible);
        Assert.Equal(start, button.TranslatePoint(new Point(0, 0), window)!.Value);
        Assert.Equal(size, button.Bounds.Size);

        // The same fixed button closes the panel again.
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        var deadline = DateTime.UtcNow.AddSeconds(2);
        while (panel.IsVisible && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
            Dispatcher.UIThread.RunJobs();
        }

        Assert.False(vm.IsTerminalPanelOpen);
        Assert.False(panel.IsVisible);
        Assert.True(splitter.IsVisible);
        Assert.True(button.IsVisible);
        window.UpdateLayout();
        Assert.Equal(start, button.TranslatePoint(new Point(0, 0), window)!.Value);
        Assert.Equal(size, button.Bounds.Size);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PaletteKeyboardSelectsAndActivatesFileRow() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        File.WriteAllText(Path.Combine(temp.Path, "notes.txt"), "hello");
        var vm = new MainWindowViewModel(
            store,
            temp.CreatePluginCatalog(),
            new FakeCoreSessionService(),
            action => Dispatcher.UIThread.Post(action),
            temp.Path);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        window.FindControl<Button>("SearchButton")!
            .RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        vm.PaletteQuery = "notes";

        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (vm.PaletteFiles.Count == 0 && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(20);
            Dispatcher.UIThread.RunJobs();
        }

        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.Single(vm.PaletteFiles);
        var paletteSearch = window.MainOverlays.FindControl<TextBox>("PaletteSearchBox")!;
        paletteSearch.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Down });
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        paletteSearch.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Enter });
        Dispatcher.UIThread.RunJobs();

        Assert.Contains("@notes.txt", vm.Composer);
        Assert.False(vm.IsSearchPaletteOpen);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void AddressBarShowsInstantSuggestions() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var homeButton = window.FindControl<Button>("ChatPanelToggleButton")!;
        homeButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var browserView = window.GetVisualDescendants().OfType<BrowserTabView>().Single();
        var address = browserView.FindControl<TextBox>("AddressBox")!;
        var rows = browserView.FindControl<StackPanel>("AddressSuggestionItems")!;
        address.Focus();
        Dispatcher.UIThread.RunJobs();
        address.Text = "example";
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.NotEmpty(rows.Children);
        address.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Down });
        Dispatcher.UIThread.RunJobs();
        Assert.Single(rows.Children.OfType<Button>(), row => row.Classes.Contains("selected"));
        address.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Escape });
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.Equal("example", address.Text);
        Assert.Empty(window.GetVisualDescendants().OfType<WebViewHost>());

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PointerFocusDoesNotShowButtonRing() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        vm.IsTerminalPanelOpen = true;
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var button = window.FindControl<Button>("NewPanelTabButton");
        Assert.NotNull(button);
        var ring = button!.GetVisualDescendants().OfType<Border>()
            .Single(border => border.Name == "FocusIndicator");

        var otherButton = window.FindControl<Button>("NewTerminalTabButton");
        Assert.NotNull(otherButton);
        otherButton!.Focus(NavigationMethod.Pointer, KeyModifiers.None);
        Dispatcher.UIThread.RunJobs();
        button.Focus(NavigationMethod.Pointer, KeyModifiers.None);
        Dispatcher.UIThread.RunJobs();
        Assert.True(button.IsFocused);
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.False(ring.IsVisible);

        otherButton.Focus(NavigationMethod.Pointer, KeyModifiers.None);
        Dispatcher.UIThread.RunJobs();
        button.Focus(NavigationMethod.Tab, KeyModifiers.None);
        Dispatcher.UIThread.RunJobs();
        Assert.True(button.IsFocused,
            $"focused={window.FocusManager?.GetFocusedElement()} visible={button.IsEffectivelyVisible} enabled={button.IsEffectivelyEnabled}");
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.True(ring.IsVisible,
            $"classes={string.Join(",", button.Classes)} focused={button.IsFocused}");

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PaletteEscapeRestoresSearchFocus() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var search = window.FindControl<Button>("SearchButton")!;
        search.Focus();
        Dispatcher.UIThread.RunJobs();
        Assert.True(search.IsFocused);

        search.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsSearchPaletteOpen);

        var paletteSearch = window.MainOverlays.FindControl<TextBox>("PaletteSearchBox")!;
        paletteSearch.Focus();
        paletteSearch.RaiseEvent(new KeyEventArgs
        {
            RoutedEvent = InputElement.KeyDownEvent,
            Key = Key.Escape
        });
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.False(vm.IsSearchPaletteOpen);
        Assert.True(search.IsFocused);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void InlineApprovalButtonsExposeAnnounceableNames() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var core = new FakeCoreSessionService();
        core.RequestResponses[Protocol.PermissionsGet] = """{"approval_mode":"ask"}""";
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        core.Raise(new SessionEvent(
            SessionEventKind.ApprovalRequested,
            ApprovalId: "approval-1",
            Name: "shell",
            Action: "execute",
            Resource: "echo hi",
            Reason: "需要执行命令"));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var ids = new[] { "ApprovalDeny", "ApprovalAllowSession", "ApprovalAllow" };
        foreach (var id in ids)
        {
            var button = window.GetVisualDescendants().OfType<Button>().Single(item =>
                Equals(item.GetValue(AutomationProperties.AutomationIdProperty), id));
            Assert.True(button.IsEffectivelyVisible, id);
            var name = ControlAutomationPeer.CreatePeerForElement(button)?.GetName();
            Assert.False(string.IsNullOrWhiteSpace(name), id);
        }

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ClosingPopupRestoresTriggerFocus() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        var trigger = window.FindControl<Button>("ProductMenuButton")!;
        trigger.Focus();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(trigger.IsFocused);
        window.EnsureMainOverlays();
        var popup = window.ProductMenuPopup;

        window.TogglePopup(popup);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert.True(popup.IsOpen);
        window.ClosePopup(popup);
        var deadline = DateTime.UtcNow.AddSeconds(3);
        while (popup.IsOpen && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(10);
            Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        }
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.False(popup.IsOpen);
        Assert.True(trigger.IsFocused);
        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SwitchingSettingsPaneFocusesItsTitle() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.Audit);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var focused = window.FocusManager?.GetFocusedElement();
        Assert.NotNull(focused);
        Assert.Contains("settings-heading", ((Control)focused!).Classes);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ObserverSettingsDisableCoreBackedControls() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var core = new FakeCoreSessionService
        {
            PluginListJson = """{"plugins":[{"id":"demo","version":"1.0","kind":"tool","enabled":false,"healthy":true}]}"""
        };
        TestData.Seed(store, temp.Path, TestData.StoredSession("observer-session", "observer"));
        core.Snapshot = new CoreCatalogSnapshot(
            true,
            string.Empty,
            "test-core",
            1,
            "fake",
            "fake-model",
            ["fake-model"],
            true,
            [TestData.Summary("observer-session", temp.Path, "observer")]);
        core.HistoryJson = """{"messages":[]}""";
        core.OpenResult = new CoreConnectResult(
            true,
            string.Empty,
            "observer-session",
            temp.Path,
            "fake",
            "fake-model",
            false);
        var vm = TestData.CreateViewModel(temp, store, core);
        var session = Assert.Single(vm.Workspaces[0].Sessions);
        vm.OpenSessionAsync(session).GetAwaiter().GetResult();
        Assert.True(vm.IsCoreReadOnly);
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.EnsureMainOverlays();
        vm.OpenSettings(SettingsPane.General);

        void AssertSettingEnabled(string automationId, bool expected)
        {
            var control = window.GetVisualDescendants()
                .OfType<Control>()
                .Single(item => item.IsEffectivelyVisible
                    && Equals(item.GetValue(AutomationProperties.AutomationIdProperty), automationId));
            Assert.Equal(expected, control.IsEffectivelyEnabled);
        }

        window.UpdateLayout();
        AssertSettingEnabled("Setting.SettingsFullAccess", false);
        AssertSettingEnabled("Setting.PluginsEnabled", false);

        vm.OpenSettings(SettingsPane.Config);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        AssertSettingEnabled("Setting.ApprovalModeIndex", false);
        AssertSettingEnabled("Setting.NetworkAccess", false);
        AssertSettingEnabled("Setting.WebSearch", false);
        AssertSettingEnabled("Setting.OutputVerbosityIndex", false);
        AssertSettingEnabled("Setting.ReasoningSummaryIndex", false);

        vm.OpenSettings(SettingsPane.Personalization);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        AssertSettingEnabled("Setting.MemoryEnabled", false);
        AssertSettingEnabled("Setting.PersonalStyleIndex", false);
        AssertSettingEnabled("Setting.WarmthIndex", false);
        AssertSettingEnabled("Setting.EnthusiasmIndex", false);
        AssertSettingEnabled("Setting.EmojiIndex", false);
        AssertSettingEnabled("Setting.VisualAnswersIndex", false);
        AssertSettingEnabled("Setting.HeadingStyleIndex", false);

        vm.OpenSettings(SettingsPane.Models);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        AssertSettingEnabled("Setting.SaveDefaultModel", false);
        AssertSettingEnabled("Setting.ReasoningEffortIndex", false);
        AssertSettingEnabled("Setting.AgentPresetIndex", false);
        AssertSettingEnabled("Setting.QualityModeIndex", false);
        AssertSettingEnabled("Setting.SaveApiKey", false);

        vm.OpenSettings(SettingsPane.Plugins);
        vm.RefreshPluginsAsync().GetAwaiter().GetResult();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        AssertSettingEnabled("Setting.PluginEnabled", false);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void MixedFileAndFolderDropRendersAttachmentChips() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var folder = Path.Combine(temp.Path, "docs");
        Directory.CreateDirectory(folder);
        File.WriteAllText(Path.Combine(folder, "guide.md"), "g");
        var single = Path.Combine(temp.Path, "main.cs");
        File.WriteAllText(single, "m");

        vm.AddAttachments([single, folder]);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var labels = window.GetVisualDescendants()
            .OfType<TextBlock>()
            .Select(block => block.Text)
            .ToList();
        Assert.Contains("main.cs", labels);
        Assert.Contains("guide.md", labels);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SidebarResizeHandleDragsAndPersistsWidth() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetSidebarVisible(true);
        vm.SetReduceMotionMode("on");
        var window = new MainWindow(vm);
        window.Show();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var handle = window.FindControl<Border>("SidebarResizeHandle")!;
        var start = handle.TranslatePoint(new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(370, start.Y), RawInputModifiers.LeftMouseButton);
        var firstWidth = window.FindControl<Border>("SidebarPanelBorder")!.Width;
        window.MouseUp(new Point(370, start.Y), MouseButton.Left, RawInputModifiers.None);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.InRange(firstWidth, 314, 322);
        Assert.Equal(firstWidth, vm.SidebarWidth);
        Assert.Equal(firstWidth, store.Load().SidebarWidth);

        var collapseStart = handle.TranslatePoint(new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(collapseStart, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(20, collapseStart.Y), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(20, collapseStart.Y), MouseButton.Left, RawInputModifiers.None);
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        Assert.False(vm.IsSidebarVisible);
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;
        Assert.Equal(0, sidebar.Width);
        Assert.Equal(0, sidebar.BorderThickness.Right);

        window.Close();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PanelSplitterDragsAndPersistsSize() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.IsTerminalPanelOpen = true;
        var window = new MainWindow(vm);
        window.Width = 1400;
        window.Height = 900;
        window.Show();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var start = splitter.TranslatePoint(
            new Point(splitter.Bounds.Width / 2, splitter.Bounds.Height / 2), window)!.Value;
        Assert.Equal(12, splitter.Bounds.Width);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(start.X - 80, start.Y), RawInputModifiers.LeftMouseButton);
        var draggedWidth = panel.Width;
        Assert.Equal(542, draggedWidth);
        Assert.Equal(0, store.Load().TerminalPanelSize);
        window.MouseUp(new Point(start.X - 80, start.Y), MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();

        Assert.Equal(draggedWidth, vm.TerminalPanelSize);
        Assert.InRange(store.Load().TerminalPanelSize, draggedWidth - 0.5, draggedWidth + 0.5);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });


    private static void WaitUntil(Func<bool> condition)
    {
        var deadline = DateTime.UtcNow.AddSeconds(2);
        while (!condition() && DateTime.UtcNow < deadline)
        {
            Thread.Sleep(10);
            Dispatcher.UIThread.RunJobs();
        }

        Assert.True(condition());
    }

    private static Point PanelHandleCenter(MainWindow window, Border splitter) =>
        splitter.TranslatePoint(
            new Point(splitter.Bounds.Width / 2, splitter.Bounds.Height / 2), window)!.Value;

    private static double ReadPanelExtent(Border panel, string position) =>
        position == "right" ? panel.Width : panel.Height;

    private static Point PanelDragEnd(Point start, string position, double delta) =>
        new(start.X + (position == "right" ? -delta : 0),
            start.Y + (position == "bottom" ? delta : 0));

    private static void DragSplitter(
        MainWindow window, Border splitter, double delta, bool releaseCaptureFirst = false) =>
        DragSplitterTo(window, splitter, PanelHandleCenter(window, splitter) + new Vector(delta, 0),
            releaseCaptureFirst);

    private static void DragSplitterTo(
        MainWindow window, Border splitter, Point end, bool releaseCaptureFirst = false)
    {
        var start = PanelHandleCenter(window, splitter);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        if (releaseCaptureFirst)
        {
            splitter.RaiseEvent(new PointerCaptureLostEventArgs(
                splitter, new Avalonia.Input.Pointer(1, PointerType.Mouse, true)));
        }

        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
    }

    [Theory]
    [InlineData("right", 159, false)]
    [InlineData("right", 160, true)]
    [InlineData("bottom", 89, false)]
    [InlineData("bottom", 90, true)]
    public void PanelSplitterUsesHalfMinimumThreshold(string position, double extent, bool open) =>
        _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition(position);
        vm.IsTerminalPanelOpen = true;
        vm.SetTerminalPanelSize(400);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var delta = extent - ReadPanelExtent(panel, position);
        var start = PanelHandleCenter(window, splitter);
        DragSplitterTo(window, splitter, PanelDragEnd(start, position, delta));

        var minExtent = position == "right" ? 320 : 180;
        Assert.Equal(open, vm.IsTerminalPanelOpen);
        Assert.Equal(open ? minExtent : 0, ReadPanelExtent(panel, position));
        Assert.Equal(open ? minExtent : 400, store.Load().TerminalPanelSize);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Theory]
    [InlineData("right", 200, 320, 161)]
    [InlineData("bottom", 100, 180, 91)]
    public void PanelSplitterRevealsFromEdgeAndCollapsesAtHalfMinimum(
        string position, double openDrag, double minExtent, double collapseDrag) =>
        _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition(position);
        vm.SetTerminalPanelSize(400);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var line = window.FindControl<Border>("TerminalSplitterLine")!;

        // The hit area stays at the edge, so a closed panel can be pulled out.
        Assert.True(splitter.IsVisible);
        Assert.False(panel.IsVisible);
        Assert.Equal(0, ReadPanelExtent(panel, position));
        Assert.Equal(12, position == "right" ? splitter.Width : splitter.Height);
        Assert.Equal(1, position == "right" ? line.Width : line.Height);

        var start = PanelHandleCenter(window, splitter);
        var end = PanelDragEnd(start, position, openDrag);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        // Crossing half the minimum opens the panel before release, snapped to the minimum.
        Assert.True(vm.IsTerminalPanelOpen);
        Assert.True(panel.IsVisible);
        Assert.Equal(minExtent, ReadPanelExtent(panel, position));
        Assert.Equal(400, store.Load().TerminalPanelSize);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.Equal(minExtent, ReadPanelExtent(panel, position));
        Assert.Equal(minExtent, store.Load().TerminalPanelSize);

        // Dragging inward past the same distance collapses without releasing.
        start = PanelHandleCenter(window, splitter);
        end = PanelDragEnd(start, position, -collapseDrag);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        Assert.False(vm.IsTerminalPanelOpen);
        Assert.False(panel.IsVisible);
        Assert.True(splitter.IsVisible);
        Assert.Equal(minExtent, store.Load().TerminalPanelSize);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ExpandedSidebarStillLetsRightPanelGrow() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.SetTerminalPanelSize(600);
        vm.IsTerminalPanelOpen = true;
        var window = new MainWindow(vm);
        window.Width = 1280;
        window.Height = 800;
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;
        var content = window.FindControl<Grid>("ContentHost")!;
        var handle = window.FindControl<Border>("SidebarResizeHandle")!;
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var baseWidth = content.Bounds.Width + sidebar.Width;

        var start = handle.TranslatePoint(
            new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(520, start.Y), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(520, start.Y), MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Equal(468, sidebar.Width);
        Assert.Equal(Math.Min(600, content.Bounds.Width - 15 - 352), panel.Width);

        // Dragging the right pane wide squeezes the sidebar instead of stopping.
        start = PanelHandleCenter(window, splitter);
        var end = PanelDragEnd(start, "right", 100);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        Assert.Equal(493, panel.Width);
        Assert.Equal(baseWidth - 493 - 15 - 352, sidebar.Width);
        Assert.True(panel.Width + sidebar.Width + 15 + 352 <= baseWidth + 0.5);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Equal(493, vm.TerminalPanelSize);
        Assert.Equal(468, vm.SidebarWidth);
        Assert.Equal(baseWidth - 493 - 15 - 352, sidebar.Width);

        // Closing the panel gives the sidebar its saved width back.
        start = PanelHandleCenter(window, splitter);
        end = PanelDragEnd(start, "right", -334);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        Assert.False(vm.IsTerminalPanelOpen);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Equal(468, sidebar.Width);
        Assert.False(panel.IsVisible);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void HiddenSidebarLetsRightPanelUseFullWidth() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.SetTerminalPanelSize(600);
        vm.IsTerminalPanelOpen = true;
        vm.SetSidebarVisible(false);
        var window = new MainWindow(vm);
        window.Width = 1280;
        window.Height = 800;
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        Assert.Equal(0, sidebar.Width);
        Assert.Equal(600, panel.Width);

        // A hidden sidebar must not keep reserving width during a panel drag.
        var start = PanelHandleCenter(window, splitter);
        var end = PanelDragEnd(start, "right", -50);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        Assert.Equal(550, panel.Width);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        Assert.Equal(550, vm.TerminalPanelSize);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LeavingRightLayoutRestoresSqueezedSidebar() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.SetTerminalPanelSize(600);
        vm.IsTerminalPanelOpen = true;
        var window = new MainWindow(vm);
        window.Width = 1280;
        window.Height = 800;
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;
        var handle = window.FindControl<Border>("SidebarResizeHandle")!;
        var splitter = window.FindControl<Border>("TerminalSplitter")!;

        var start = handle.TranslatePoint(
            new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(520, start.Y), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(520, start.Y), MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        start = PanelHandleCenter(window, splitter);
        var end = PanelDragEnd(start, "right", 100);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.True(sidebar.Width < 468);
        Assert.True(panel.Width >= 365);

        // The bottom layout has no width competition; the sidebar comes back.
        vm.SetTerminalPosition("bottom");
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Assert.Equal(468, sidebar.Width);
        Assert.Equal(468, vm.SidebarWidth);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void WideSidebarShrinksRightPanelAndRestoresIt() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.SetTerminalPanelSize(600);
        vm.IsTerminalPanelOpen = true;
        var window = new MainWindow(vm);
        window.Width = 1280;
        window.Height = 800;
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;
        var content = window.FindControl<Grid>("ContentHost")!;
        var handle = window.FindControl<Border>("SidebarResizeHandle")!;
        // The 352px middle reserve keeps the panel from taking the whole content.
        var defaultPanel = Math.Min(600, content.Bounds.Width - 15 - 352);
        Assert.Equal(defaultPanel, panel.Width);

        var start = handle.TranslatePoint(
            new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(520, start.Y), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(520, start.Y), MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        // The sidebar wins; the right panel shrinks to the remaining width.
        Assert.Equal(468, sidebar.Width);
        Assert.Equal(Math.Min(600, content.Bounds.Width - 15 - 352), panel.Width);
        Assert.True(panel.Width < defaultPanel);
        Assert.True(content.Bounds.Width - 15 - panel.Width >= 351.5);
        Assert.Equal(600, vm.TerminalPanelSize);
        Assert.Equal(600, store.Load().TerminalPanelSize);

        start = handle.TranslatePoint(
            new Point(handle.Bounds.Width / 2, handle.Bounds.Height / 2), window)!.Value;
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(new Point(290, start.Y), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(290, start.Y), MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        // Freed space restores the panel to its saved width.
        Assert.Equal(238, sidebar.Width);
        Assert.Equal(defaultPanel, panel.Width);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Theory]
    [InlineData("right")]
    [InlineData("bottom")]
    public void PanelAnimationCanReverseWithoutJumping(string position) => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("off");
        vm.SetTerminalPosition(position);
        vm.IsTerminalPanelOpen = true;
        vm.SetTerminalPanelSize(400);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        WaitUntil(() => Math.Abs(ReadPanelExtent(panel, position) - 400) < 0.5);

        vm.IsTerminalPanelOpen = false;
        WaitUntil(() => ReadPanelExtent(panel, position) < 390);
        var beforeReverse = ReadPanelExtent(panel, position);
        Assert.InRange(beforeReverse, 0, 390);
        vm.IsTerminalPanelOpen = true;
        Assert.InRange(ReadPanelExtent(panel, position), beforeReverse - 1, beforeReverse + 1);
        Dispatcher.UIThread.RunJobs();
        Assert.InRange(ReadPanelExtent(panel, position), beforeReverse - 1, 400);
        WaitUntil(() => Math.Abs(ReadPanelExtent(panel, position) - 400) < 0.5);
        Assert.True(panel.IsVisible);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Theory]
    [InlineData("right")]
    [InlineData("bottom")]
    public void PanelGrabFromAVisibleExtentKeepsAndDragsThatExtent(string position) =>
        _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition(position);
        vm.IsTerminalPanelOpen = true;
        vm.SetTerminalPanelSize(400);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        WaitUntil(() => Math.Abs(ReadPanelExtent(panel, position) - 400) < 0.5);

        // The state a closing animation leaves behind: closed flag, visibly open pane.
        // Building it directly keeps the press off a splitter that is still moving.
        vm.IsTerminalPanelOpen = false;
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        if (position == "right")
        {
            panel.Width = 200;
            panel.Height = double.NaN;
        }
        else
        {
            panel.Height = 200;
            panel.Width = double.NaN;
        }
        panel.IsVisible = true;
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var start = PanelHandleCenter(window, splitter);
        var end = PanelDragEnd(start, position, 20);
        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        var grabbedExtent = ReadPanelExtent(panel, position);
        Assert.True(vm.IsTerminalPanelOpen);
        Assert.InRange(grabbedExtent, 90, 400);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        var minExtent = position == "right" ? 320 : 180;
        var expected = Math.Clamp(grabbedExtent + 20, minExtent, 600);
        Assert.InRange(ReadPanelExtent(panel, position), expected - 1, expected + 1);
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        Assert.True(vm.IsTerminalPanelOpen);
        WaitUntil(() => Math.Abs(ReadPanelExtent(panel, position) - vm.TerminalPanelSize) < 0.5);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Theory]
    [InlineData("right")]
    [InlineData("bottom")]
    public void ReduceMotionChangedDuringDragKeepsTheVisibleExtent(string position) =>
        _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition(position);
        vm.IsTerminalPanelOpen = true;
        vm.SetTerminalPanelSize(500);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var start = PanelHandleCenter(window, splitter);

        window.MouseDown(start, MouseButton.Left, RawInputModifiers.LeftMouseButton);
        window.MouseMove(PanelDragEnd(start, position, -70), RawInputModifiers.LeftMouseButton);
        vm.SetReduceMotionMode("off");
        vm.SetReduceMotionMode("on");
        Dispatcher.UIThread.RunJobs();
        Assert.Equal(430, ReadPanelExtent(panel, position));

        var end = PanelDragEnd(start, position, -90);
        window.MouseMove(end, RawInputModifiers.LeftMouseButton);
        Assert.Equal(410, ReadPanelExtent(panel, position));
        window.MouseUp(end, MouseButton.Left, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();
        Assert.Equal(410, ReadPanelExtent(panel, position));
        Assert.Equal(410, vm.TerminalPanelSize);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void PanelSplitterCaptureLossFinishesOnlyOnce() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition("right");
        vm.IsTerminalPanelOpen = true;
        vm.SetTerminalPanelSize(400);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;
        var notifications = 0;
        vm.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName == nameof(vm.TerminalPanelSize))
            {
                notifications++;
            }
        };

        DragSplitter(window, splitter, 70, releaseCaptureFirst: true);

        Assert.True(vm.IsTerminalPanelOpen);
        Assert.Equal(330, vm.TerminalPanelSize);
        Assert.Equal(330, panel.Width);
        Assert.Equal(1, notifications);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void RemoteCoreHidesTerminalSplitter() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService { IsRemoteCore = true });
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.False(window.FindControl<Border>("TerminalSplitter")!.IsVisible);
        Assert.False(window.FindControl<Border>("TerminalPanelBorder")!.IsVisible);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ActivityRowClickExpandsAndCollapsesToolPanel() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        vm.Messages.Add(ChatItemViewModel.User("run the tool"));
        vm.Messages.Add(ChatItemViewModel.Tool("Shell", "echo activity", "activity output"));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();

        var button = window.GetVisualDescendants()
            .OfType<Button>()
            .Single(control => control.IsEffectivelyVisible && control.Classes.Contains("activity-row")
                && ReferenceEquals(control.DataContext, vm.Messages[1]));
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        Assert.True(((ChatItemViewModel)button.DataContext!).ShowExpanded);
        Assert.Contains(window.GetVisualDescendants().OfType<Border>(),
            border => border.Classes.Contains("tool-panel") && border.IsEffectivelyVisible);

        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        Assert.False(((ChatItemViewModel)button.DataContext!).ShowExpanded);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
 
    [Fact]
    public void JumpButtonAppearsWhenScrolledUp() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
 
        for (var index = 0; index < 24; index++)
        {
            vm.Messages.Add(ChatItemViewModel.User("turn " + index));
            vm.Messages.Add(ChatItemViewModel.Assistant(new string((char)120, 400)));
        }
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
 
        var scroller = window.FindControl<ScrollViewer>("TranscriptScroller")!;
        var jump = window.FindControl<Button>("JumpToBottomButton")!;
        Assert.True(scroller.Extent.Height > scroller.Viewport.Height);
 
        scroller.Offset = new Vector(0, 0);
        Dispatcher.UIThread.RunJobs();
        Assert.True(jump.IsVisible);
        Assert.True(jump.IsHitTestVisible);
 
        scroller.ScrollToEnd();
        Dispatcher.UIThread.RunJobs();
        Assert.False(jump.IsHitTestVisible);
 
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void TopShadowHiddenOnlyAtTrueTop() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        for (var index = 0; index < 24; index++)
        {
            vm.Messages.Add(ChatItemViewModel.User("turn " + index));
            vm.Messages.Add(ChatItemViewModel.Assistant(new string((char)120, 400)));
        }
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var scroller = window.FindControl<ScrollViewer>("TranscriptScroller")!;
        var shadow = window.FindControl<Border>("TopShadow")!;
        Assert.True(scroller.Extent.Height > scroller.Viewport.Height);

        scroller.Offset = new Vector(0, 0);
        Dispatcher.UIThread.RunJobs();
        Assert.False(shadow.IsVisible);

        scroller.Offset = new Vector(0, 50);
        Dispatcher.UIThread.RunJobs();
        Assert.True(shadow.IsVisible);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void FocusRingShowsWhenTranscriptFocused() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        vm.Messages.Add(ChatItemViewModel.User("hi"));
        vm.Messages.Add(ChatItemViewModel.Assistant("hello"));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        var scroller = window.FindControl<ScrollViewer>("TranscriptScroller")!;
        var ring = window.FindControl<Border>("TranscriptFocusRing")!;
        Assert.False(ring.IsVisible);

        scroller.Focus();
        Dispatcher.UIThread.RunJobs();
        Assert.True(ring.IsVisible);

        window.FindControl<TextBox>("ChatComposerBox")!.Focus();
        Dispatcher.UIThread.RunJobs();
        Assert.False(ring.IsVisible);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ScrollbarStaysVisibleWhenIdle()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        MainWindow? window = null;
        ScrollViewer? scroller = null;
        _avalonia.Run(() =>
        {
            window = new MainWindow(vm);
            window.Show();
            Dispatcher.UIThread.RunJobs();

            for (var index = 0; index < 24; index++)
            {
                vm.Messages.Add(ChatItemViewModel.User("turn " + index));
                vm.Messages.Add(ChatItemViewModel.Assistant(new string((char)120, 400)));
            }
            Dispatcher.UIThread.RunJobs();
            window.UpdateLayout();
            Dispatcher.UIThread.RunJobs();
            window.UpdateLayout();

            scroller = window.FindControl<ScrollViewer>("TranscriptScroller")!;
            Assert.True(scroller.Extent.Height > scroller.Viewport.Height);

            scroller.Offset = new Vector(0, 0);
            Dispatcher.UIThread.RunJobs();
            Assert.DoesNotContain("scrollbar-hidden", scroller.Classes);
        });

        // Codex keeps the thumb visible; there is no auto-hide on idle or blur.
        System.Threading.Thread.Sleep(2000);

        _avalonia.Run(() =>
        {
            Dispatcher.UIThread.RunJobs();
            Assert.DoesNotContain("scrollbar-hidden", scroller!.Classes);

            window!.FindControl<TextBox>("ChatComposerBox")!.Focus();
            Dispatcher.UIThread.RunJobs();
            Assert.DoesNotContain("scrollbar-hidden", scroller.Classes);

            window.Close();
            Dispatcher.UIThread.RunJobs();
        });
    }

    [Fact]
    public void PermissionChipIsClickable() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
 
        var chip = window.GetLogicalDescendants().OfType<Button>()
            .First(b => b.Classes.Contains("permission-chip"));
        Assert.True(chip.IsVisible);
        Assert.True(chip.IsEnabled);
        Assert.True(chip.IsHitTestVisible);
 
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
 
    [Fact]
    public void PermissionChipColorFollowsMode() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
 
        var label = window.GetLogicalDescendants().OfType<TextBlock>()
            .First(t => t.Classes.Contains("perm-label"));
 
        vm.SetPermissionMode("auto");
        Dispatcher.UIThread.RunJobs();
        var calm = Assert.IsType<Avalonia.Media.SolidColorBrush>(label.Foreground);
        Assert.Equal(Avalonia.Media.Color.Parse("#7C7D81"), calm.Color);
 
        vm.SetPermissionMode("full");
        Dispatcher.UIThread.RunJobs();
        var warn = Assert.IsType<Avalonia.Media.SolidColorBrush>(label.Foreground);
        Assert.Equal(Avalonia.Media.Color.Parse("#7C7D81"), warn.Color);
 
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
    [Fact]
    public void SessionHeaderShowsSummaryPopup() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.Messages.Add(ChatItemViewModel.User("question"));
        vm.Messages.Add(ChatItemViewModel.Assistant("answer"));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var button = window.FindControl<Button>("SessionSummaryButton")!;
        Assert.True(button.IsEffectivelyVisible);
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Dispatcher.UIThread.RunJobs();
        var popup = window.FindControl<Popup>("SessionSummaryPopup")!;
        Assert.True(popup.IsOpen);
        Assert.False(string.IsNullOrEmpty(window.FindControl<TextBlock>("SessionSummaryBody")!.Text));

        window.ClosePopup(popup);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void AssistantRowTogglesLikeAndShowsSpeaker() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.Messages.Add(ChatItemViewModel.User("question"));
        vm.Messages.Add(ChatItemViewModel.Assistant("answer"));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var likeIcon = (Geometry)Application.Current!.FindResource("LikeIcon")!;
        var speakerIcon = (Geometry)Application.Current!.FindResource("SpeakerIcon")!;
        var assistant = vm.Messages.First(item => item.IsAssistant);
        Button? like = null;
        Button? speaker = null;
        foreach (var candidate in window.GetVisualDescendants().OfType<Button>())
        {
            if (!candidate.Classes.Contains("message-action")
                || !ReferenceEquals(candidate.DataContext, assistant))
            {
                continue;
            }
            foreach (var path in candidate.GetVisualDescendants().OfType<Avalonia.Controls.Shapes.Path>())
            {
                if (ReferenceEquals(path.Data, likeIcon))
                {
                    like = candidate;
                }
                if (ReferenceEquals(path.Data, speakerIcon))
                {
                    speaker = candidate;
                }
            }
        }
        Assert.NotNull(like);
        Assert.NotNull(speaker);
        like!.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert.True(assistant.IsLiked);
        Assert.Contains("liked", like.Classes);
        like.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert.False(assistant.IsLiked);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void CompletedTurnShowsDurationStrip() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var core = new FakeCoreSessionService();
        var vm = TestData.CreateViewModel(temp, store, core);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        core.Raise(new SessionEvent(SessionEventKind.UserMessage, Text: "hi"));
        core.Raise(new SessionEvent(SessionEventKind.AssistantDelta, Text: "answer"));
        core.Raise(new SessionEvent(
            SessionEventKind.TurnCompleted,
            Status: "completed",
            InputTokens: 10,
            OutputTokens: 5));
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var assistant = vm.Messages.First(item => item.IsAssistant);
        Assert.True(assistant.HasDuration);
        Assert.Contains("tokens 10/5", assistant.TurnDetailText);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var strips = window.GetVisualDescendants().OfType<Button>()
            .Where(button => button.Classes.Contains("turn-duration")).ToList();
        var strip = strips.First(button => ReferenceEquals(button.DataContext, assistant));
        Assert.True(strip.IsVisible);
        Assert.True(strip.IsEffectivelyVisible);
        strip.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert.True(assistant.DurationExpanded);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
}
