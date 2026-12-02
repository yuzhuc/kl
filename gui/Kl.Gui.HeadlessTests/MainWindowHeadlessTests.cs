using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;
using Avalonia.Threading;
using Kl.Gui.Tests;
using Kl.Gui.ViewModels;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class MainWindowHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public MainWindowHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Fact]
    public void WindowShowsAndEverySettingsPaneRenders() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);

        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert.True(window.IsVisible);

        foreach (var pane in Enum.GetValues<SettingsPane>())
        {
            vm.OpenSettings(pane);
            Dispatcher.UIThread.RunJobs();

            var visible = window.GetLogicalDescendants()
                .OfType<StackPanel>()
                .Where(panel => panel.Classes.Contains("settings-pane") && panel.IsVisible)
                .ToList();

            Assert.Single(visible);
        }

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ClosingTheWindowHidesItWhenTrayModeIsOn() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        var closed = false;
        window.Closed += (_, _) => closed = true;

        MainWindow.CloseToTrayEnabled = true;
        try
        {
            window.Show();
            Dispatcher.UIThread.RunJobs();
            window.Close();
            Dispatcher.UIThread.RunJobs();

            Assert.False(closed);
            Assert.False(window.IsVisible);
        }
        finally
        {
            MainWindow.CloseToTrayEnabled = false;
            window.Close();
            Dispatcher.UIThread.RunJobs();
        }
    });

    [Fact]
    public void SettingsSearchHidesNonMatchingCards() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);

        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        var search = window.SettingsOverlay.FindControl<TextBox>("SettingsSearchBox");
        Assert.NotNull(search);
        search.Text = "no-such-setting";
        Dispatcher.UIThread.RunJobs();

        var noMatch = window.SettingsOverlay.FindControl<TextBlock>("SettingsNoMatch");
        Assert.NotNull(noMatch);
        Assert.True(noMatch.IsVisible);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SettingsSearchJumpsToPaneWithMatch() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        var auditPane = window.GetLogicalDescendants().OfType<StackPanel>()
            .Single(panel => panel.Classes.Contains("settings-pane") && Equals(panel.Tag, "Audit"));
        var probe = new Kl.Gui.Controls.HighlightTextBlock { Text = "mock-settings-hit" };
        auditPane.Children.Add(new Border { Child = probe });

        var search = window.SettingsOverlay.FindControl<TextBox>("SettingsSearchBox")!;
        search.Text = "mock-settings-hit";
        Dispatcher.UIThread.RunJobs();

        Assert.Equal(SettingsPane.Audit, vm.ActiveSettingsPane);
        Assert.False(window.SettingsOverlay.FindControl<TextBlock>("SettingsNoMatch")!.IsVisible);
        Assert.Equal("mock-settings-hit", probe.HighlightQuery);
        Assert.NotNull(probe.Inlines);

        // Class styles must reach the derived control, or labels lose their typography.
        var heading = window.GetLogicalDescendants().OfType<Kl.Gui.Controls.HighlightTextBlock>()
            .First(block => block.Classes.Contains("settings-heading"));
        Assert.Equal(16, heading.FontSize);
        var title = window.GetLogicalDescendants().OfType<Kl.Gui.Controls.HighlightTextBlock>()
            .First(block => block.Classes.Contains("settings-title"));
        Assert.Equal(13, title.FontSize);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LanguageSelectIsInGeneralPane() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        var select = window.GetVisualDescendants().OfType<ComboBox>()
            .Single(control => control.Name == "LanguageSelect");
        Assert.True(select.IsEffectivelyVisible);
        var generalPane = window.GetVisualDescendants().OfType<StackPanel>()
            .Single(panel => panel.Classes.Contains("settings-pane") && Equals(panel.Tag, "General"));
        Assert.Contains(select, generalPane.GetVisualDescendants().OfType<ComboBox>());

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SettingsSearchFindsLanguage() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        var search = window.SettingsOverlay.FindControl<TextBox>("SettingsSearchBox")!;
        search.Text = "语言";
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();

        var select = window.GetVisualDescendants().OfType<ComboBox>()
            .Single(control => control.Name == "LanguageSelect");
        Assert.True(select.IsEffectivelyVisible);
        Assert.False(window.SettingsOverlay.FindControl<TextBlock>("SettingsNoMatch")!.IsVisible);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LanguageChangeClearsSearchQuery() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        var search = window.SettingsOverlay.FindControl<TextBox>("SettingsSearchBox")!;
        search.Text = "语言";
        Dispatcher.UIThread.RunJobs();

        vm.LanguageIndex = 2;
        Dispatcher.UIThread.RunJobs();

        Assert.Equal(string.Empty, search.Text);
        Assert.False(window.SettingsOverlay.FindControl<TextBlock>("SettingsNoMatch")!.IsVisible);

        vm.LanguageIndex = 0;
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void LanguageSwitchUpdatesXamlAndCachedLabels() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService())!;
        vm.LanguageIndex = 1;
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.EnsureMainOverlays();

        List<string?> Texts() => window.GetLogicalDescendants()
            .OfType<TextBlock>()
            .Select(block => block.Text)
            .ToList();

        bool HasButtonContent(string text) => window.GetLogicalDescendants()
            .OfType<Button>()
            .Any(button => Equals(button.Content, text));
        bool HasPlaceholder(string text) => window.GetLogicalDescendants()
            .OfType<TextBox>()
            .Any(box => box.PlaceholderText == text);

        Assert.Contains("创建、学习和探索", Texts());
        Assert.Contains("构建、调试和发布", Texts());
        Assert.True(HasButtonContent("文件"));
        Assert.True(HasPlaceholder("搜索会话"));

        vm.LanguageIndex = 2;
        Dispatcher.UIThread.RunJobs();
        Assert.Contains("Create, learn and explore", Texts());
        Assert.Contains("Build, debug and ship", Texts());
        Assert.DoesNotContain("创建、学习和探索", Texts());
        Assert.True(HasButtonContent("File"));
        Assert.True(HasPlaceholder("Search sessions"));

        vm.LanguageIndex = 1;
        Dispatcher.UIThread.RunJobs();
        Assert.Contains("创建、学习和探索", Texts());
        Assert.DoesNotContain("Create, learn and explore", Texts());
        Assert.True(HasButtonContent("文件"));

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void SettingsRendersAsAPage() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        Assert.True(vm.IsSettingsPage);
        Assert.False(window.FindControl<Grid>("ContentHost")!.IsEnabled);
        Assert.False(window.FindControl<Border>("SidebarPanelBorder")!.IsEnabled);
        // The page starts after the rail, so the rail stays visible and usable.
        Assert.Equal(new Thickness(52, 0, 0, 0), window.FindControl<ContentControl>("SettingsOverlayHost")!.Margin);
        Assert.Contains("active", window.FindControl<Button>("SettingsRailButton")!.Classes);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void EscapeClosesSettingsPageAndRestoresPreviousPage() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        vm.Navigate(AppSection.Library);
        vm.OpenSettings(SettingsPane.General);
        Dispatcher.UIThread.RunJobs();

        window.KeyPressQwerty(PhysicalKey.Escape, RawInputModifiers.None);
        Dispatcher.UIThread.RunJobs();

        Assert.False(vm.IsSettingsOpen);
        Assert.False(vm.IsSettingsPage);
        Assert.True(vm.IsLibraryPage);
        Assert.True(window.FindControl<Grid>("ContentHost")!.IsEnabled);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

}
