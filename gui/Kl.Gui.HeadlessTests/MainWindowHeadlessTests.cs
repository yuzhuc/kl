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

[Collection("avalonia")]
public sealed class MarkdownCodeHeaderTests
{
    private readonly AvaloniaFixture _avalonia;
    public MarkdownCodeHeaderTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }
    [Fact]
    public void CodeHeaderMatchesCodex() => _avalonia.Run(() =>
    {
        var block = new Kl.Gui.Controls.MarkdownTextBlock { Text = "```python\nprint(1)\n```" };
        var window = new Window { Content = block };
        window.Show();
        var app = Application.Current!;
        var initial = app.RequestedThemeVariant;
        var initialHistoryApply = Kl.Gui.Controls.MarkdownTextBlock.HistoryApplyActive;
        Kl.Gui.Controls.MarkdownTextBlock.HistoryApplyActive = true; // sync rebuilds, bypass 40ms timer flake
        try
        {
            AssertCodeHeader(Avalonia.Styling.ThemeVariant.Light, "#2B2D31", "#6F7176", "#6F7176");
            AssertCodeHeader(Avalonia.Styling.ThemeVariant.Dark, "#A6A6A9", "#B6B6B9", "#7E7F82");
        }
        finally
        {
            if (!Equals(app.RequestedThemeVariant, initial))
            {
                app.RequestedThemeVariant = initial;
            }
            Kl.Gui.Controls.MarkdownTextBlock.HistoryApplyActive = initialHistoryApply;
            window.Close();
            Dispatcher.UIThread.RunJobs();
        }
        void AssertCodeHeader(Avalonia.Styling.ThemeVariant variant, string label, string icon, string action)
        {
            app.RequestedThemeVariant = variant;
            // Rebuilds are synchronous under HistoryApplyActive (set above); pumps drive
            // the async theme propagation. Sleep-first: an immediate pump after the
            // setter starves the switch (proven by probe: pump-first times out solo).
            var expectedLabel = Avalonia.Media.Color.Parse(label);
            var deadline = DateTime.UtcNow + TimeSpan.FromSeconds(10);
            TextBlock labelBlock = null!;
            Avalonia.Media.SolidColorBrush labelBrush = null!;
            while (true)
            {
                Thread.Sleep(50);
                Dispatcher.UIThread.RunJobs();
                labelBlock = block.GetLogicalDescendants().OfType<TextBlock>().Single(t => t.Text == "python");
                labelBrush = Assert.IsType<Avalonia.Media.SolidColorBrush>(labelBlock.Foreground);
                if (labelBrush.Color == expectedLabel || DateTime.UtcNow >= deadline)
                {
                    break;
                }
            }
            Assert.Equal(expectedLabel, labelBrush.Color);
            var headerStack = (StackPanel)labelBlock.Parent!;
            var iconPath = (Avalonia.Controls.Shapes.Path)headerStack.Children[0];
            var iconBrush = Assert.IsType<Avalonia.Media.SolidColorBrush>(iconPath.Stroke);
            Assert.Equal(Avalonia.Media.Color.Parse(icon), iconBrush.Color);
            var header = (Grid)headerStack.Parent!;
            Assert.Equal(30, header.Height);
            var card = (Border)header.Parent!.Parent!;
            Assert.Equal(16, card.CornerRadius.TopLeft);
            var actions = (StackPanel)header.Children[1];
            var wrapIcon = (Avalonia.Controls.Shapes.Path)((Button)actions.Children[0]).Content!;
            var wrapBrush = Assert.IsType<Avalonia.Media.SolidColorBrush>(wrapIcon.Stroke);
            Assert.Equal(Avalonia.Media.Color.Parse(action), wrapBrush.Color);
        }
    });
}

[Collection("avalonia")]
public sealed class TranscriptShadowTests
{
    private readonly AvaloniaFixture _avalonia;
    public TranscriptShadowTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }
    [Fact]
    public void ShadowOverlaySitsAboveTranscript() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var scroller = window.FindControl<ScrollViewer>("TranscriptScroller");
        Assert.NotNull(scroller);
        var parent = (Panel)scroller.Parent!;
        var shadow = parent.Children.OfType<Border>().Single(b => b.Height == 32);
        var gradient = Assert.IsType<Avalonia.Media.LinearGradientBrush>(shadow.Background);
        Assert.Equal(4, gradient.GradientStops.Count);
        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
}
[Collection("avalonia")]
public sealed class HistoryShimmerHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public HistoryShimmerHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Timer sweep must move the highlight through layout; arranged visuals repaint every compositor frame.
    // RenderTargetBitmap.Save writes nothing headless, so motion is asserted via Bounds instead of pixels.
    [Fact]
    public void ShimmerBarMovesThroughLayoutAcrossTicks()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        MainWindow? window = null;
        Border? pill = null;
        Border? bar = null;
        _avalonia.Run(() =>
        {
            window = new MainWindow(vm);
            window.Show();
            Dispatcher.UIThread.RunJobs();
            bar = window.HistoryShimmerBar1;
            pill = (Border)bar.Parent!.Parent!;
            ((Control)pill.Parent!).IsVisible = true; // skeleton stack, local value overrides binding
            Dispatcher.UIThread.RunJobs();
        });
        var left1 = 0.0;
        var x1 = 0.0;
        _avalonia.Run(() =>
        {
            left1 = Canvas.GetLeft(bar!);
            x1 = bar!.Bounds.X;
        });
        Thread.Sleep(250); // UI thread keeps ticking the 32ms shimmer timer
        var left2 = 0.0;
        var x2 = 0.0;
        _avalonia.Run(() =>
        {
            Dispatcher.UIThread.RunJobs();
            left2 = Canvas.GetLeft(bar!);
            x2 = bar!.Bounds.X;
            window!.Close();
            Dispatcher.UIThread.RunJobs();
        });

        Assert.NotEqual(left1, left2);
        Assert.NotEqual(x1, x2);
    }
}
[Collection("avalonia")]
public sealed class ComposerFocusHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public ComposerFocusHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Codex parity: composer input never shows a focus ring; the card keeps its own 1px border.
    [Fact]
    public void FocusedComposerBoxHasNoFocusRing() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        var box = window.HeroComposerBox.IsVisible ? window.HeroComposerBox : window.ChatComposerBox;
        Assert.True(box.IsVisible);
        Assert.True(box.Focus());
        Dispatcher.UIThread.RunJobs();
        Assert.True(box.IsKeyboardFocusWithin);

        var part = box.GetVisualDescendants().OfType<Border>().First(b => b.Name == "PART_BorderElement");
        Assert.Equal(new Thickness(0), part.BorderThickness);
        var brush = part.BorderBrush as Avalonia.Media.SolidColorBrush;
        Assert.True(brush is null || brush.Color.A == 0);
        foreach (var shadow in part.BoxShadow)
            Assert.Equal(0, shadow.Color.A);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
}
[Collection("avalonia")]
public sealed class PermissionFlyoutHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public PermissionFlyoutHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Codex parity: permission picker opens with a fast fade-only transition of about 150ms, no slide.
    [Fact]
    public void PermissionFlyoutFadesInAt150ms()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        MainWindow? window = null;
        Flyout? flyout = null;
        _avalonia.Run(() =>
        {
            window = new MainWindow(vm);
            window.Show();
            Dispatcher.UIThread.RunJobs();
            var chip = window.PermissionChipButton;
            flyout = (Flyout)chip.Flyout!;
            flyout.ShowAt(chip);
            Dispatcher.UIThread.RunJobs();
        });
        Thread.Sleep(500); // let the 150ms fade finish on the UI thread
        _avalonia.Run(() =>
        {
            Dispatcher.UIThread.RunJobs();
            Assert.True(flyout!.IsOpen);
            Assert.Equal(1, window!.PermissionFlyoutCard.Opacity);
            var fade = window.PermissionFlyoutCard.Transitions!
                .OfType<Avalonia.Animation.DoubleTransition>()
                .First(t => t.Property == Visual.OpacityProperty);
            Assert.Equal(TimeSpan.FromMilliseconds(150), fade.Duration);
            flyout.Hide();
            window.Close();
            Dispatcher.UIThread.RunJobs();
        });
    }
}
[Collection("avalonia")]
public sealed class ReasoningFlyoutHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public ReasoningFlyoutHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // The effort flyout must open and run its Opened handler even with stub core data.
    [Fact]
    public void ReasoningFlyoutOpensWithStubCore()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        MainWindow? window = null;
        Flyout? flyout = null;
        _avalonia.Run(() =>
        {
            window = new MainWindow(vm);
            window.Show();
            Dispatcher.UIThread.RunJobs();
            var chip = window.ReasoningChipButton;
            flyout = (Flyout)chip.Flyout!;
            flyout.ShowAt(chip);
            Dispatcher.UIThread.RunJobs();
        });
        Thread.Sleep(600); // let the 200ms fade finish on the UI thread
        _avalonia.Run(() =>
        {
            Dispatcher.UIThread.RunJobs();
            Assert.True(flyout!.IsOpen);
            Assert.Equal(1, window!.ReasoningFlyoutCard.Opacity);
            Assert.True(vm.IsComposerEffortFlyoutOpen);
            flyout.Hide();
            window.Close();
            Dispatcher.UIThread.RunJobs();
        });
    }
}
[Collection("avalonia")]
public sealed class FabParityHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public FabParityHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Codex FAB live spec Dec 8 (supersedes codex-fab-03): d28 circle, transparent fill, 1px ring #1B1B1E, arrow #9E9FA1, hover/distance-proof across 2 sessions.
    [Fact]
    public void JumpToBottomMatchesCodexFab() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        var app = Application.Current!;
        var initial = app.RequestedThemeVariant;
        try
        {
            app.RequestedThemeVariant = Avalonia.Styling.ThemeVariant.Dark;
            var fab = window.JumpToBottomButton;
            fab.IsVisible = true;
            window.Show();
            Dispatcher.UIThread.RunJobs();

            Assert.Equal(28, fab.Width);
            Assert.Equal(28, fab.Height);
            Assert.Equal(new CornerRadius(14), fab.CornerRadius);
            Assert.Equal(Avalonia.Media.Color.Parse("#1B1B1E"),
                ((Avalonia.Media.SolidColorBrush)fab.BorderBrush!).Color);
            var arrow = (Avalonia.Controls.Shapes.Path)fab.Content!;
            Assert.Equal(Avalonia.Media.Color.Parse("#9E9FA1"),
                ((Avalonia.Media.SolidColorBrush)arrow.Stroke!).Color);
            var fade = fab.Transitions!.OfType<Avalonia.Animation.DoubleTransition>()
                .Single(t => t.Property == Visual.OpacityProperty);
            Assert.Equal(TimeSpan.FromSeconds(0.04), fade.Duration); // Codex 40ms fade
            Assert.True(app.TryFindResource("AttachHoverFill", app.ActualThemeVariant, out var hoverObj));
            var hover = Assert.IsType<Avalonia.Media.SolidColorBrush>(hoverObj);
            Assert.Equal(Avalonia.Media.Color.Parse("#323436"), hover.Color);
        }
        finally
        {
            if (!Equals(app.RequestedThemeVariant, initial))
            {
                app.RequestedThemeVariant = initial;
            }
            window.Close();
            Dispatcher.UIThread.RunJobs();
        }
    });
}
[Collection("avalonia")]
public sealed class ThemeParityHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public ThemeParityHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Every brush the dark theme defines must resolve under light too, else visuals go Unset.
    [Fact]
    public void LightThemeResolvesFormerlyDarkOnlyKeys() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);
        var app = Application.Current!;
        var initial = app.RequestedThemeVariant;
        try
        {
            app.RequestedThemeVariant = Avalonia.Styling.ThemeVariant.Light;
            window.Show();
            Dispatcher.UIThread.RunJobs();

            foreach (var key in new[] { "JumpRing", "JumpArrow", "AttachHoverFill", "ComposerPlaceholderFill", "PermissionCalmText", "SendIdleFill", "SendIdleArrowFill" })
            {
                Assert.True(app.TryFindResource(key, app.ActualThemeVariant, out var value), key);
                Assert.IsType<Avalonia.Media.SolidColorBrush>(value);
            }
        }
        finally
        {
            if (!Equals(app.RequestedThemeVariant, initial))
            {
                app.RequestedThemeVariant = initial;
            }
            window.Close();
            Dispatcher.UIThread.RunJobs();
        }
    });
}
[Collection("avalonia")]
public sealed class FieldFocusHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public FieldFocusHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // Plain fields take the gray 1px focus ring; Fluent blue must never leak through.
    [Fact]
    public void FieldAndDialogBoxesShowGrayFocusRing() => _avalonia.Run(() =>
    {
        var app = Application.Current!;
        var initial = app.RequestedThemeVariant;
        try
        {
            app.RequestedThemeVariant = Avalonia.Styling.ThemeVariant.Dark;
            AssertFieldRing("field");
            AssertFieldRing("dialog-plain");
        }
        finally
        {
            if (!Equals(app.RequestedThemeVariant, initial))
            {
                app.RequestedThemeVariant = initial;
            }
        }

        void AssertFieldRing(string cls)
        {
            var box = new TextBox();
            box.Classes.Add(cls);
            var window = new Window { Content = box };
            window.Show();
            Dispatcher.UIThread.RunJobs();
            Assert.True(box.Focus());
            Dispatcher.UIThread.RunJobs();
            Assert.True(box.IsKeyboardFocusWithin);

            var part = box.GetVisualDescendants().OfType<Border>()
                .First(b => b.Name == "PART_BorderElement");
            Assert.Equal(new Thickness(1), part.BorderThickness);
            Assert.Equal(Avalonia.Media.Color.Parse("#34343A"),
                ((Avalonia.Media.SolidColorBrush)part.BorderBrush!).Color);

            window.Close();
            Dispatcher.UIThread.RunJobs();
        }
    });
}
[Collection("avalonia")]
public sealed class FabVisibilityHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public FabVisibilityHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    // The jump button must appear once the transcript scrolls up from the bottom.
    [Fact]
    public void JumpButtonAppearsWhenScrolledUp()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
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
            scroller.Offset = new Vector(0, scroller.Extent.Height - scroller.Viewport.Height - 200);
            Dispatcher.UIThread.RunJobs();
        });
        Thread.Sleep(300);
        _avalonia.Run(() =>
        {
            Dispatcher.UIThread.RunJobs();
            Assert.Equal(1, window!.JumpToBottomButton.Opacity);
            Assert.True(window.JumpToBottomButton.IsHitTestVisible);
            window.Close();
            Dispatcher.UIThread.RunJobs();
        });
    }
}
