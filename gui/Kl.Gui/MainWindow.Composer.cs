using System.Collections.Specialized;
using Avalonia;
using System.Diagnostics;
using System.ComponentModel;
using Avalonia.Animation;
using Avalonia.Animation.Easings;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Transformation;
using Avalonia.Platform.Storage;
using Avalonia.Styling;
using Avalonia.Threading;
using Kl.Client;
using Kl.Gui.Services;
using Kl.Gui.ViewModels;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private void OnActivityClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Button { DataContext: ChatItemViewModel item } button)
        {
            return;
        }

        item.Toggle();
        if (!item.ShowExpanded)
        {
            return;
        }

        // The panel is laid out after this event; scroll it into view once it exists.
        var panel = (button.Parent as Panel)?.Children
            .OfType<Control>()
            .LastOrDefault(child => child.IsVisible && !ReferenceEquals(child, button));
        if (panel is not null)
        {
            Dispatcher.UIThread.Post(() => panel.BringIntoView(), DispatcherPriority.Background);
        }
    }

    private static bool TryNumberSlot(Key key, out int slot)
    {
        slot = key switch
        {
            >= Key.D1 and <= Key.D9 => key - Key.D1,
            >= Key.NumPad1 and <= Key.NumPad9 => key - Key.NumPad1,
            _ => -1
        };
        return slot >= 0;
    }

    internal async void OnRenameKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        if (eventArgs.Key == Key.Enter)
        {
            eventArgs.Handled = true;
            _viewModel.ConfirmRename();
        }
        else if (eventArgs.Key == Key.Escape)
        {
            eventArgs.Handled = true;
            _viewModel.CloseDialogs();
        }
        await Task.CompletedTask;
    }

    // ---- composer "/" commands and "@" file mentions ----

    private enum ComposerSuggestionMode
    {
        None,
        Slash,
        At
    }

    private sealed record ComposerSuggestionItem(
        string Label,
        string Detail,
        char Trigger,
        Action? Run = null,
        string Insert = "");

    private ComposerSuggestionMode _composerSuggestionMode;
    private ComposerToken _composerToken;
    private TextBox? _composerSuggestionBox;
    private readonly List<ComposerSuggestionItem> _composerSuggestionItems = [];
    private int _composerSuggestionIndex = -1;

    private IReadOnlyList<ComposerSuggestionItem> SlashCommands =>
    [
        new("new", Loc.T("新建会话"), '/', () => _ = _viewModel.NewSessionAsync()),
        new("compact", Loc.T("压缩当前会话的上下文"), '/', () => _ = _viewModel.CompactActiveSessionAsync()),
        new("fork", Loc.T("把当前会话复制为分支"), '/', () => _ = _viewModel.ForkActiveSessionAsync()),
        new("settings", Loc.T("打开设置"), '/', () => _viewModel.OpenSettings()),
        new("plugins", Loc.T("打开插件页"), '/', () => _viewModel.Navigate(AppSection.Plugins)),
        new("library", Loc.T("打开资料库"), '/', () => _viewModel.Navigate(AppSection.Library)),
        new("projects", Loc.T("打开项目页"), '/', () => _viewModel.Navigate(AppSection.Projects)),
        new("doctor", Loc.T("运行 KL Core 诊断（设置 → 模型与连接查看）"), '/', () => _ = _viewModel.RunDoctorAsync()),
        new("review", Loc.T("运行代码审查"), '/', () =>
        {
            _viewModel.OpenSettings(SettingsPane.CodeReview);
            _ = _viewModel.RunReviewAsync();
        })
    ];

    private void OnComposerTextChanged(object? sender, TextChangedEventArgs eventArgs)
    {
        if (sender is not TextBox box)
        {
            return;
        }

        // The hidden composer twin shares the same bound text; reacting to it would
        // close the menu immediately (its caret is 0). Only the focused one counts.
        if (!box.IsVisible || !box.IsFocused)
        {
            return;
        }

        RefreshComposerSuggestions(box);
    }

    private void RefreshComposerSuggestions(TextBox box)
    {
        if (!ComposerSuggestionRules.TryGetToken(box.Text, box.CaretIndex, out var token))
        {
            CloseComposerSuggestions();
            return;
        }

        _composerToken = token;
        _composerSuggestionBox = box;
        _composerSuggestionMode = token.Trigger == '/'
            ? ComposerSuggestionMode.Slash
            : ComposerSuggestionMode.At;

        if (token.Trigger == '/')
        {
            var query = token.Query.Trim();
            var commands = SlashCommands
                .Where(item => query.Length == 0
                    || item.Label.Contains(query, StringComparison.OrdinalIgnoreCase)
                    || item.Detail.Contains(query, StringComparison.OrdinalIgnoreCase))
                .ToList();
            ShowComposerSuggestions(commands, Loc.T("命令"));
            return;
        }

        var matches = ComposerSuggestionRules.Filter(GetComposerFiles(), token.Query, 40)
            .Select(path =>
            {
                var folder = Path.GetDirectoryName(path)?.Replace('\\', '/');
                return new ComposerSuggestionItem(
                    Path.GetFileName(path),
                    string.IsNullOrEmpty(folder) ? Loc.T("根目录") : folder,
                    '@',
                    Insert: "@" + path + " ");
            })
            .ToList();
        ShowComposerSuggestions(matches, Loc.T("文件"));
    }

    private void ShowComposerSuggestions(IReadOnlyList<ComposerSuggestionItem> items, string header)
    {
        ComposerMenuHeader.Text = header;
        ComposerMenuCard.Width = _composerSuggestionMode == ComposerSuggestionMode.Slash ? 340 : 400;
        ComposerMenuItems.Children.Clear();
        _composerSuggestionItems.Clear();
        _composerSuggestionItems.AddRange(items);
        _composerSuggestionIndex = items.Count > 0 ? 0 : -1;

        if (items.Count == 0)
        {
            ComposerMenuItems.Children.Add(new TextBlock
            {
                Text = Loc.T("没有匹配项"),
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.Parse("#727275")),
                Margin = new Thickness(10, 6, 10, 8)
            });
        }
        else
        {
            for (var index = 0; index < items.Count; index++)
            {
                ComposerMenuItems.Children.Add(BuildComposerSuggestionRow(items[index], index));
            }
        }

        ApplyComposerSuggestionSelection();
        if (!IsPopupOpen(ComposerMenuPopup))
        {
            OpenPopup(ComposerMenuPopup);
            ComposerMenuCard.Opacity = 0;
            Dispatcher.UIThread.Post(() => ComposerMenuCard.Opacity = 1, DispatcherPriority.Render);
        }
    }

    private Button BuildComposerSuggestionRow(ComposerSuggestionItem item, int index)
    {
        var badge = new Border
        {
            Width = 22,
            Height = 22,
            CornerRadius = new CornerRadius(6),
            Background = new SolidColorBrush(Color.Parse("#232326")),
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center,
            Child = new TextBlock
            {
                Text = item.Trigger.ToString(),
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.Parse("#A0A1A3")),
                HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Center,
                VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center
            }
        };

        var title = new TextBlock
        {
            Text = item.Label,
            FontSize = 13,
            Foreground = new SolidColorBrush(Color.Parse("#E3E4E6")),
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center,
            Margin = new Thickness(8, 0, 0, 0)
        };

        var detail = new TextBlock
        {
            Text = item.Detail,
            FontSize = 11.5,
            Foreground = new SolidColorBrush(Color.Parse("#727275")),
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
            Margin = new Thickness(10, 0, 0, 0)
        };

        var layout = new Grid
        {
            // Fixed title column so every description starts on the same x.
            ColumnDefinitions = new ColumnDefinitions("Auto,88,*"),
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center
        };
        layout.Children.Add(badge);
        Grid.SetColumn(title, 1);
        layout.Children.Add(title);
        Grid.SetColumn(detail, 2);
        layout.Children.Add(detail);

        var button = new Button { Content = layout };
        button.Classes.Add("composer-menu-row");
        button.Click += (_, _) => CommitComposerSuggestion(item);
        button.PointerEntered += (_, _) =>
        {
            _composerSuggestionIndex = index;
            ApplyComposerSuggestionSelection();
        };
        return button;
    }

    private void ApplyComposerSuggestionSelection()
    {
        for (var index = 0; index < ComposerMenuItems.Children.Count; index++)
        {
            if (ComposerMenuItems.Children[index] is Button row)
            {
                row.Classes.Set("selected", index == _composerSuggestionIndex);
            }
        }

        if (_composerSuggestionIndex >= 0
            && _composerSuggestionIndex < ComposerMenuItems.Children.Count
            && ComposerMenuItems.Children[_composerSuggestionIndex] is Control selected)
        {
            selected.BringIntoView();
        }
    }

    private void MoveComposerSuggestion(int delta)
    {
        if (_composerSuggestionItems.Count == 0)
        {
            return;
        }

        _composerSuggestionIndex = (_composerSuggestionIndex + delta + _composerSuggestionItems.Count)
            % _composerSuggestionItems.Count;
        ApplyComposerSuggestionSelection();
    }

    private void CommitComposerSuggestion(ComposerSuggestionItem item)
    {
        var box = _composerSuggestionBox;
        if (box is null)
        {
            return;
        }

        var replacement = item.Trigger == '@' ? item.Insert : string.Empty;
        var (text, caret) = ComposerSuggestionRules.ReplaceToken(
            box.Text ?? string.Empty,
            box.CaretIndex,
            _composerToken,
            replacement);
        CloseComposerSuggestions();
        box.Text = text;
        box.CaretIndex = Math.Clamp(caret, 0, text.Length);
        box.Focus();
        item.Run?.Invoke();
    }

    private void CloseComposerSuggestions()
    {
        _composerSuggestionMode = ComposerSuggestionMode.None;
        _composerSuggestionItems.Clear();
        _composerSuggestionIndex = -1;
        ComposerMenuItems.Children.Clear();
        ClosePopup(ComposerMenuPopup);
    }

    private List<string> GetComposerFiles()
    {
        var workspace = _viewModel.WorkspacePath;
        // WorkspaceFileIndex caches per workspace, so no second cache is needed.
        return WorkspaceFileIndex.Files(workspace).ToList();
    }

    private async void OnComposerKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        if (ComposerMenuPopup.IsOpen)
        {
            switch (eventArgs.Key)
            {
                case Key.Down when _composerSuggestionItems.Count > 0:
                    MoveComposerSuggestion(1);
                    eventArgs.Handled = true;
                    return;
                case Key.Up when _composerSuggestionItems.Count > 0:
                    MoveComposerSuggestion(-1);
                    eventArgs.Handled = true;
                    return;
                case Key.Enter or Key.Tab when _composerSuggestionItems.Count > 0:
                    CommitComposerSuggestion(_composerSuggestionItems[_composerSuggestionIndex]);
                    eventArgs.Handled = true;
                    return;
                case Key.Escape:
                    CloseComposerSuggestions();
                    eventArgs.Handled = true;
                    return;
            }
        }

        if (eventArgs.Key != Key.Enter)
        {
            return;
        }

        var modifiers = eventArgs.KeyModifiers;
        var send = modifiers.HasFlag(KeyModifiers.Control)
            || (_viewModel.SendsOnEnter
                && !modifiers.HasFlag(KeyModifiers.Shift)
                && !modifiers.HasFlag(KeyModifiers.Alt));
        if (!send)
        {
            return;
        }

        eventArgs.Handled = true;
        CloseComposerSuggestions();
        await _viewModel.SendAsync();
        FocusComposer();
        ScrollTranscript();
    }

    private void OnWindowPointerPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        HidePreviewCards();
        HideDropIndicator();
        if (IsPopupOpen(ComposerMenuPopup)
            && !ComposerCard.IsPointerOver
            && !ComposerMenuCard.IsPointerOver)
        {
            CloseComposerSuggestions();
        }

        if (!MorePopup.IsOpen || MoreButton.IsPointerOver || MoreMenuCard.IsPointerOver)
        {
            return;
        }

        CloseMoreMenu();
    }

    private void OnWindowActivated(object? sender, EventArgs eventArgs) => _windowActive = true;

    private void OnWindowDeactivated(object? sender, EventArgs eventArgs)
    {
        _windowActive = false;
        HideDropIndicator();
        HideMoreMenu();
        CloseComposerSuggestions();
    }

    private void OnWindowKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        if (_viewModel.IsShortcutCapturing)
        {
            eventArgs.Handled = true;
            if (eventArgs.Key == Key.Escape)
            {
                _viewModel.CancelShortcutCapture();
                return;
            }

            if (FormatShortcutGesture(eventArgs.Key, eventArgs.KeyModifiers) is { } captured)
            {
                _viewModel.ApplyShortcutGesture(captured);
            }

            return;
        }

        if (_viewModel.NumberShortcuts && TryNumberSlot(eventArgs.Key, out var slot))
        {
            if (eventArgs.KeyModifiers == KeyModifiers.Control && slot < 5)
            {
                eventArgs.Handled = true;
                _viewModel.CloseSettings();
                _viewModel.Navigate(slot switch
                {
                    0 => AppSection.Chat,
                    1 => AppSection.Library,
                    2 => AppSection.Plugins,
                    3 => AppSection.Automation,
                    _ => AppSection.Projects
                });
                return;
            }

            if (eventArgs.KeyModifiers == KeyModifiers.Alt)
            {
                eventArgs.Handled = true;
                _ = _viewModel.OpenSessionShortcutAsync(slot);
                return;
            }
        }

        if (_viewModel.IsPluginsPage && eventArgs.Key == Key.F && (eventArgs.KeyModifiers == KeyModifiers.Control || eventArgs.KeyModifiers == KeyModifiers.Meta))
        {
            eventArgs.Handled = true;
            if (_viewModel.IsSkillsList)
            {
                SkillSearchBox.Focus();
            }
            else
            {
                PluginSearchBox.Focus();
            }
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.HasPendingApproval)
        {
            eventArgs.Handled = true;
            _ = _viewModel.RespondApprovalAsync("deny");
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.IsProviderModelFormOpen)
        {
            eventArgs.Handled = true;
            _viewModel.CloseProviderModelForm();
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.IsProviderFormOpen)
        {
            eventArgs.Handled = true;
            _viewModel.CloseProviderForm();
            return;
        }

        // Esc clears the settings search first; a second Esc leaves settings,
        // matching Codex's settings page.
        if (eventArgs.Key == Key.Escape && _viewModel.IsSettingsOpen)
        {
            eventArgs.Handled = true;
            if (!string.IsNullOrEmpty(SettingsSearchBox.Text))
            {
                SettingsSearchBox.Text = string.Empty;
                ApplySettingsSearch();
            }
            else
            {
                _viewModel.CloseSettings();
                RestoreFocusReturn(_settingsFocusReturn);
            }

            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.ShowPluginDetail)
        {
            eventArgs.Handled = true;
            _viewModel.ClosePluginDetail();
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.ShowSkillDetail)
        {
            eventArgs.Handled = true;
            _viewModel.CloseSkillDetail();
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.IsCreateProjectDialogOpen)
        {
            eventArgs.Handled = true;
            _viewModel.CloseCreateProjectDialog();
            return;
        }

        if (eventArgs.Key == Key.Escape && _viewModel.IsCloseConfirmOpen)
        {
            eventArgs.Handled = true;
            _viewModel.CloseCloseConfirm();
            return;
        }

        if (eventArgs.Key == Key.Escape
            && (_viewModel.IsRenameDialogOpen
                || _viewModel.IsDeleteDialogOpen
                || _viewModel.IsAutomationDialogOpen
                || _viewModel.IsAutomationDeleteDialogOpen))
        {
            eventArgs.Handled = true;
            _viewModel.CloseDialogs();
            return;
        }
    }

    /// <summary>Runs before focused controls so Ctrl+letter shortcuts still work in the terminal.</summary>
    private void OnWindowShortcutTunnel(object? sender, KeyEventArgs eventArgs)
    {
        if (_viewModel.IsShortcutCapturing)
        {
            return;
        }

        if (FormatShortcutGesture(eventArgs.Key, eventArgs.KeyModifiers) is { } gesture
            && _viewModel.FindShortcut(gesture) is { } shortcut)
        {
            eventArgs.Handled = true;
            ExecuteShortcut(shortcut.ActionId);
        }
    }

    private void ExecuteShortcut(string actionId)
    {
        switch (actionId)
        {
            case "newChat":
                OnNewSessionClicked(this, new RoutedEventArgs());
                break;
            case "archiveChat":
                _viewModel.ArchiveActiveSession();
                break;
            case "copyLastCodeBlock":
                _ = CopyLastCodeBlockAsync();
                break;
            case "markUnread":
                _viewModel.ToggleActiveSessionUnread();
                break;
            case "togglePin":
                _viewModel.ToggleActiveSessionPinned();
                break;
            case "searchSessions":
                if (_viewModel.IsSettingsOpen)
                {
                    SettingsSearchBox.Focus();
                }
                else
                {
                    SearchBox.Focus();
                }

                break;
            case "openSettings":
                _viewModel.OpenSettings();
                break;
            case "toggleTerminal":
                ToggleTerminalFromAnyPage();
                break;
            case "closeWindow":
                _closeRequestedByShortcut = true;
                Close();
                break;
        }
    }

    private static string? FormatShortcutGesture(Key key, KeyModifiers modifiers)
    {
        if (IsModifierKey(key))
        {
            return null;
        }

        var hasModifier = (modifiers & (KeyModifiers.Control | KeyModifiers.Shift
            | KeyModifiers.Alt | KeyModifiers.Meta)) != 0;
        var isFunctionKey = key is >= Key.F1 and <= Key.F12;
        if (!hasModifier && !isFunctionKey)
        {
            return null;
        }

        var parts = new List<string>();
        if (modifiers.HasFlag(KeyModifiers.Control))
        {
            parts.Add("Ctrl");
        }

        if (modifiers.HasFlag(KeyModifiers.Shift))
        {
            parts.Add("Shift");
        }

        if (modifiers.HasFlag(KeyModifiers.Alt))
        {
            parts.Add("Alt");
        }

        if (modifiers.HasFlag(KeyModifiers.Meta))
        {
            parts.Add("Win");
        }

        if (FormatShortcutKey(key) is not { } label)
        {
            return null;
        }

        parts.Add(label);
        return string.Join("+", parts);
    }

    private static bool IsModifierKey(Key key) =>
        key is Key.LeftCtrl or Key.RightCtrl
            or Key.LeftShift or Key.RightShift
            or Key.LeftAlt or Key.RightAlt
            or Key.LWin or Key.RWin;

    private static string? FormatShortcutKey(Key key) => key switch
    {
        >= Key.D0 and <= Key.D9 => ((char)('0' + (key - Key.D0))).ToString(),
        >= Key.NumPad0 and <= Key.NumPad9 => ((char)('0' + (key - Key.NumPad0))).ToString(),
        Key.OemComma => ",",
        Key.OemPeriod => ".",
        Key.OemSemicolon => ";",
        Key.OemQuestion => "/",
        Key.OemMinus => "-",
        Key.OemPlus => "=",
        Key.OemOpenBrackets => "[",
        Key.OemCloseBrackets => "]",
        Key.OemPipe => "\\",
        Key.OemTilde => "`",
        Key.OemQuotes => "'",
        Key.Space => "Space",
        Key.Enter => "Enter",
        Key.Tab => "Tab",
        Key.Back => "Backspace",
        Key.Delete => "Delete",
        Key.Up => "Up",
        Key.Down => "Down",
        Key.Left => "Left",
        Key.Right => "Right",
        Key.Home => "Home",
        Key.End => "End",
        Key.PageUp => "PageUp",
        Key.PageDown => "PageDown",
        _ => key.ToString()
    };

    private async Task CopyLastCodeBlockAsync()
    {
        if (_viewModel.LastAssistantCodeBlock() is not { } code)
        {
            _viewModel.ReportError(Loc.T("当前聊天没有可复制的代码块。"));
            return;
        }

        var clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard is null)
        {
            return;
        }

        try
        {
            await clipboard.SetTextAsync(code);
        }
        catch (Exception error)
        {
            _viewModel.ReportError(Loc.F("无法复制代码块：{0}", (error.Message)));
        }
    }

    private void OnWindowClosing(object? sender, WindowClosingEventArgs eventArgs)
    {
        if (CloseToTrayEnabled && !_exiting && !IsSmoke)
        {
            eventArgs.Cancel = true;
            var action = _viewModel.CloseWindowAction;
            var confirm = action == "always"
                || (action == "shortcut" && _closeRequestedByShortcut);
            _closeRequestedByShortcut = false;
            if (confirm)
            {
                _viewModel.OpenCloseConfirm();
            }
            else
            {
                Hide();
            }
            return;
        }

        StopShellTimers();
        if (_viewModel.IsBusy)
        {
            _ = _viewModel.CancelAsync();
        }
        _ = _viewModel.ShutdownAsync();
    }

    private void OnReasoningFlyoutOpened(object? sender, EventArgs eventArgs)
    {
        _viewModel.IsComposerEffortFlyoutOpen = true;
        ReasoningFlyoutCard.Opacity = 0;
        Dispatcher.UIThread.Post(() => ReasoningFlyoutCard.Opacity = 1, DispatcherPriority.Render);
        ResetComposerPanels();
        _viewModel.RefreshComposerReasoningEfforts();
        _viewModel.RefreshComposerModelSelection();
        // Open at the current tier instantly; slides are only for presses and releases.
        StopReasoningSlide();
        UpdateReasoningThumb();
        Dispatcher.UIThread.Post(UpdateReasoningThumb, DispatcherPriority.Render);
    }

    private void OnReasoningFlyoutClosed(object? sender, EventArgs eventArgs)
    {
        _viewModel.IsComposerEffortFlyoutOpen = false;
        ResetComposerPanels();
    }

    /// <summary>
    /// Swaps to the model list like Codex: the card height tweens while the effort
    /// view slides up and out and the list slides up from below.
    /// </summary>
    private void OnComposerModelPickerClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (ComposerModelPanel.IsVisible)
        {
            return;
        }

        _viewModel.RefreshComposerModelSelection();

        // Park the list below the card so it can enter from +10px.
        ComposerModelPanel.Opacity = 0;
        ComposerModelPanelTransform.Y = 10;
        ComposerModelPanel.IsVisible = true;

        // Measure at natural width so the auto-sized card can follow the longest model name.
        ComposerModelPanel.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var targetHeight = ComposerModelPanel.DesiredSize.Height + 10;
        // Hold the popup window at the taller card while the height tweens: the OS
        // coalesces per-frame window resizes, which turns the animation into steps.
        ReasoningFlyoutHost.Height = Math.Max(ReasoningFlyoutCard.Bounds.Height, targetHeight) + 4;
        AnimateComposerCardHeight(targetHeight);

        Dispatcher.UIThread.Post(() =>
        {
            ComposerModelPanel.Opacity = 1;
            ComposerModelPanelTransform.Y = 0;
            ComposerEffortTopRow.Opacity = 0;
            ComposerEffortTopRowTransform.Y = -10;
            ComposerEffortSliderMotion.Opacity = 0;
            ComposerEffortSliderMotionTransform.Y = -10;
        }, DispatcherPriority.Render);

        _composerPanelSwitchTimer?.Stop();
        var timer = new DispatcherTimer { Interval = ComposerPanelSwitchDuration };
        timer.Tick += (_, _) =>
        {
            timer.Stop();
            if (ReferenceEquals(_composerPanelSwitchTimer, timer))
            {
                _composerPanelSwitchTimer = null;
                ComposerEffortPanel.IsVisible = false;
                ReasoningFlyoutCard.Height = double.NaN;
                ReasoningFlyoutHost.Height = targetHeight + 4;
            }
        };
        _composerPanelSwitchTimer = timer;
        timer.Start();
    }

    /// <summary>Restores the effort page and clears the height tween for the next open.</summary>
    private void ResetComposerPanels()
    {
        _composerPanelSwitchTimer?.Stop();
        _composerPanelSwitchTimer = null;
        StopComposerCardHeightAnimation();
        ReasoningFlyoutCard.Height = double.NaN;
        ReasoningFlyoutHost.Height = double.NaN;
        ComposerEffortPanel.IsVisible = true;
        ComposerEffortTopRow.Opacity = 1;
        ComposerEffortTopRowTransform.Y = 0;
        ComposerEffortSliderMotion.Opacity = 1;
        ComposerEffortSliderMotionTransform.Y = 0;
        ComposerModelPanel.Opacity = 0;
        ComposerModelPanelTransform.Y = 10;
        ComposerModelPanel.IsVisible = false;
    }

    private void OnComposerModelClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ComposerModelRow row })
        {
            _viewModel.SelectComposerModel(row);
            ReasoningChipButton.Flyout?.Hide();
        }
    }

    private void OnReasoningTrackSizeChanged(object? sender, SizeChangedEventArgs eventArgs) =>
        UpdateReasoningThumb();

    private bool _reasoningDragging;
    private bool _reasoningPressTracked;
    private double _reasoningPressX;
    private double _reasoningPressScreenX;
    private double _reasoningDragFraction;
    private double _reasoningShownFraction;
    private DispatcherTimer? _reasoningSlideTimer;
    private double? _reasoningSlideTarget;
    private DispatcherTimer? _composerPanelSwitchTimer;
    private DispatcherTimer? _composerCardHeightTimer;
    private static readonly TimeSpan ReasoningSlideDuration = TimeSpan.FromMilliseconds(260);
    private static readonly TimeSpan ComposerPanelSwitchDuration = TimeSpan.FromMilliseconds(340);
    private static readonly TimeSpan ComposerCardHeightDuration = TimeSpan.FromMilliseconds(320);
    private static readonly Easing ComposerEnterEase =
        new SplineEasing { X1 = 0.19, Y1 = 1, X2 = 0.22, Y2 = 1 };
    private const double ReasoningThumbPressedScale = 32.0 / 28.0;

    /// <summary>The XAML translate transform that slides the knob without a layout pass.</summary>
    private TranslateTransform ReasoningThumbTransform =>
        (TranslateTransform)((TransformGroup)ReasoningThumb.RenderTransform!).Children[1];

    /// <summary>The XAML scale transform that grows the knob around its centre while held.</summary>
    private ScaleTransform ReasoningThumbScaleTransform =>
        (ScaleTransform)((TransformGroup)ReasoningThumb.RenderTransform!).Children[0];

    private TranslateTransform ComposerEffortTopRowTransform =>
        (TranslateTransform)ComposerEffortTopRow.RenderTransform!;

    private TranslateTransform ComposerEffortSliderMotionTransform =>
        (TranslateTransform)ComposerEffortSliderMotion.RenderTransform!;

    private TranslateTransform ComposerModelPanelTransform =>
        (TranslateTransform)ComposerModelPanel.RenderTransform!;

    private void SetReasoningThumbPressed(bool pressed)
    {
        var scale = pressed ? ReasoningThumbPressedScale : 1.0;
        ReasoningThumbScaleTransform.ScaleX = scale;
        ReasoningThumbScaleTransform.ScaleY = scale;
    }

    /// <summary>
    /// Layout height transitions do not tick inside the flyout, so the card height
    /// is tweened here with Codex's --cubic-enter curve.
    /// </summary>
    private void AnimateComposerCardHeight(double target)
    {
        StopComposerCardHeightAnimation();
        var from = ReasoningFlyoutCard.Bounds.Height;
        if (Math.Abs(target - from) < 0.5)
        {
            ReasoningFlyoutCard.Height = target;
            return;
        }

        var started = Environment.TickCount64;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(16) };
        timer.Tick += (_, _) =>
        {
            var t = Math.Clamp(
                (Environment.TickCount64 - started) / ComposerCardHeightDuration.TotalMilliseconds, 0, 1);
            if (t >= 1)
            {
                StopComposerCardHeightAnimation();
                ReasoningFlyoutCard.Height = target;
                return;
            }

            ReasoningFlyoutCard.Height = from + (target - from) * ComposerEnterEase.Ease(t);
        };
        _composerCardHeightTimer = timer;
        timer.Start();
    }

    private void StopComposerCardHeightAnimation()
    {
        _composerCardHeightTimer?.Stop();
        _composerCardHeightTimer = null;
    }

    /// <summary>
    /// Slides the knob to a fraction over <see cref="ReasoningSlideDuration"/> so
    /// clicks glide instead of snapping; the tween is driven here to keep the
    /// 260ms cubic-out curve used for presses and releases.
    /// </summary>
    private void SlideReasoningThumb(double target)
    {
        StopReasoningSlide();
        var from = _reasoningShownFraction;
        if (Math.Abs(target - from) < 0.005)
        {
            PositionReasoningThumb(target);
            return;
        }

        _reasoningSlideTarget = target;
        var started = Environment.TickCount64;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(16) };
        timer.Tick += (_, _) =>
        {
            var t = Math.Clamp(
                (Environment.TickCount64 - started) / ReasoningSlideDuration.TotalMilliseconds,
                0,
                1);
            if (t >= 1)
            {
                StopReasoningSlide();
                PositionReasoningThumb(target);
                return;
            }

            var eased = 1 - Math.Pow(1 - t, 3); // CubicEaseOut
            PositionReasoningThumb(from + (target - from) * eased);
        };
        _reasoningSlideTimer = timer;
        timer.Start();
    }

    private void StopReasoningSlide()
    {
        _reasoningSlideTimer?.Stop();
        _reasoningSlideTimer = null;
        _reasoningSlideTarget = null;
    }

    private void OnReasoningTrackPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (!eventArgs.GetCurrentPoint(ReasoningTrack).Properties.IsLeftButtonPressed)
        {
            return;
        }

        _reasoningDragging = true;
        _reasoningPressTracked = false;
        SetReasoningThumbPressed(true);
        _reasoningPressX = eventArgs.GetPosition(ReasoningTrack).X;
        // Screen X, not track X: changing the preview label resizes the chip, which
        // moves this popup (and the track) under a stationary pointer.
        _reasoningPressScreenX = ReasoningTrack.PointToScreen(eventArgs.GetPosition(ReasoningTrack)).X;
        eventArgs.Pointer.Capture(ReasoningTrack);
        // Slide to the clicked position; the first real movement takes over as a drag.
        if (FractionForX(_reasoningPressX) is { } pressed)
        {
            _reasoningDragFraction = pressed;
            _viewModel.PreviewReasoningEffort(EffortForFraction(pressed));
            SlideReasoningThumb(pressed);
        }

        eventArgs.Handled = true;
    }

    private void OnReasoningTrackMoved(object? sender, PointerEventArgs eventArgs)
    {
        if (!_reasoningDragging)
        {
            return;
        }

        var position = eventArgs.GetPosition(ReasoningTrack);
        var x = position.X;
        var screenX = ReasoningTrack.PointToScreen(position).X;
        if (!_reasoningPressTracked)
        {
            // Ignore click jitter so the press animation is not cut short.
            if (Math.Abs(screenX - _reasoningPressScreenX) < 8)
            {
                eventArgs.Handled = true;
                return;
            }

            _reasoningPressTracked = true;
            StopReasoningSlide();
        }

        DragReasoningThumb(x);
        eventArgs.Handled = true;
    }

    private void OnReasoningTrackReleased(object? sender, PointerReleasedEventArgs eventArgs)
    {
        if (!_reasoningDragging)
        {
            return;
        }

        _reasoningDragging = false;
        SetReasoningThumbPressed(false);
        eventArgs.Pointer.Capture(null);
        var count = _viewModel.ComposerReasoningEffortOptions.Count;
        var tierFraction = count > 1
            ? Math.Round(_reasoningDragFraction * (count - 1)) / (count - 1)
            : 0;
        _viewModel.SetComposerReasoningEffort(EffortForFraction(_reasoningDragFraction));
        _viewModel.ClearReasoningEffortPreview();
        SlideReasoningThumb(tierFraction);
    }

    /// <summary>Drops the drag if capture is lost (for example on Alt+Tab).</summary>
    private void OnReasoningTrackCaptureLost(object? sender, PointerCaptureLostEventArgs eventArgs)
    {
        if (!_reasoningDragging)
        {
            return;
        }

        _reasoningDragging = false;
        SetReasoningThumbPressed(false);
        StopReasoningSlide();
        _viewModel.ClearReasoningEffortPreview();
        UpdateReasoningThumb();
    }

    /// <summary>
    /// Moves the knob continuously under the pointer; the label previews the
    /// nearest tier and the knob snaps onto that tier on release.
    /// </summary>
    private void DragReasoningThumb(double x)
    {
        if (FractionForX(x) is not { } fraction)
        {
            return;
        }

        _reasoningDragFraction = fraction;
        _viewModel.PreviewReasoningEffort(EffortForFraction(fraction));
        PositionReasoningThumb(fraction);
    }

    /// <summary>Maps a pointer X to a knob fraction; null before layout.</summary>
    private double? FractionForX(double x)
    {
        var width = ReasoningTrack.Bounds.Width;
        var thumbWidth = ReasoningThumb.Bounds.Width;
        var travel = width - thumbWidth;
        if (travel <= 0)
        {
            return null;
        }

        // Map the pointer to the thumb centre so the knob stays under the cursor.
        return Math.Clamp((x - (thumbWidth / 2)) / travel, 0, 1);
    }

    private void UpdateReasoningThumb()
    {
        if (_reasoningDragging)
        {
            return;
        }

        var count = _viewModel.ComposerReasoningEffortOptions.Count;
        var index = Math.Clamp(_viewModel.ComposerReasoningEffortIndex, 0, Math.Max(0, count - 1));
        var fraction = count > 1 ? index / (count - 1.0) : 0;

        // A live slide already lands on this fraction; a fast write, a same-tier
        // click or a re-post after layout must not cut it short.
        if (_reasoningSlideTimer is not null
            && _reasoningSlideTarget is { } target
            && Math.Abs(target - fraction) < 0.005)
        {
            return;
        }

        StopReasoningSlide();
        _reasoningDragFraction = fraction;
        PositionReasoningThumb(fraction);
    }

    private void PositionReasoningThumb(double fraction)
    {
        var width = ReasoningTrack.Bounds.Width;
        var thumbWidth = ReasoningThumb.Bounds.Width;
        var travel = Math.Max(0, width - thumbWidth);
        ReasoningThumbTransform.X = travel * fraction;

        // The fill runs from the track start to the thumb centre.
        ReasoningFill.Width = Math.Clamp(travel * fraction + (thumbWidth / 2), 0, width);

        // One dot per tier, centred on where the thumb stops.
        var count = Math.Max(1, _viewModel.ComposerReasoningEffortOptions.Count);
        var offset = (thumbWidth / 2) - 2;
        var ticks = new[]
        {
            ReasoningTick0, ReasoningTick1, ReasoningTick2, ReasoningTick3,
            ReasoningTick4, ReasoningTick5, ReasoningTick6, ReasoningTick7
        };
        for (var index = 0; index < ticks.Length; index++)
        {
            var visible = index < count;
            ticks[index].IsVisible = visible;
            if (!visible)
            {
                continue;
            }
            Canvas.SetLeft(ticks[index], count > 1 ? travel * index / (count - 1.0) + offset : offset);
            Canvas.SetTop(ticks[index], 2);
        }

        _reasoningShownFraction = fraction;
        UpdateReasoningFillColor(fraction);
    }

    /// <summary>
    /// The whole fill turns from the accent blue towards purple as the knob
    /// moves right; the tier, not the position inside the bar, picks the colour.
    /// A faint left-to-right ramp keeps the bar from looking flat.
    /// </summary>
    private void UpdateReasoningFillColor(double fraction)
    {
        var purple = _viewModel.ReasoningPurple;
        var blue = Color.Parse(_viewModel.AccentColorHex);
        var t = Math.Pow(Math.Clamp(fraction, 0, 1), 0.8);
        ReasoningFill.Background = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
            EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
            GradientStops =
            {
                // The left end keeps a visible blue lean; the right end carries the
                // full tier purple so the bar keeps a left-to-right gradient.
                new GradientStop(LerpColor(blue, purple, t * (0.3 + 0.3 * t)), 0),
                new GradientStop(LerpColor(blue, purple, t), 1)
            }
        };
    }

    private static Color LerpColor(Color from, Color to, double t) => Color.FromArgb(
        Lerp(from.A, to.A, t),
        Lerp(from.R, to.R, t),
        Lerp(from.G, to.G, t),
        Lerp(from.B, to.B, t));

    private static byte Lerp(byte from, byte to, double t) =>
        (byte)Math.Round(from + (to - from) * t);

    private string EffortForFraction(double fraction)
    {
        var options = _viewModel.ComposerReasoningEffortOptions;
        if (options.Count == 0)
        {
            return "default";
        }
        var index = (int)Math.Round(Math.Clamp(fraction, 0, 1) * (options.Count - 1));
        return options[Math.Clamp(index, 0, options.Count - 1)].Id;
    }
}
