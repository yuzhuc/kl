using System.Diagnostics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using Avalonia.VisualTree;
using Kl.Gui.Controls;
using Kl.Gui.Services;
using Kl.Gui.ViewModels;

namespace Kl.Gui.Views;

public partial class BrowserTabView : UserControl
{
    private readonly BrowserTabViewModel _tab;
    private readonly Func<string> _workspacePath;
    private readonly Action _openTerminal;
    private readonly List<BrowserSuggestion> _suggestions = [];
    private WebViewHost? _webView;
    private TopLevel? _topLevel;
    private int _suggestionIndex = -1;
    private bool _suppressSuggestions;
    private bool _shown = true;
    private bool _initialized;

    public BrowserTabView()
        : this(new BrowserTabViewModel(), static () => string.Empty, static () => { })
    {
    }

    public BrowserTabView(BrowserTabViewModel tab, Func<string> workspacePath, Action openTerminal)
    {
        InitializeComponent();
        _tab = tab;
        _workspacePath = workspacePath;
        _openTerminal = openTerminal;
        DataContext = tab;
        AddressSuggestionsPopup.PlacementTarget = AddressBorder;
        AddressBorder.AddHandler(
            PointerPressedEvent,
            OnAddressPointerPressed,
            RoutingStrategies.Tunnel,
            handledEventsToo: true);
        AttachedToVisualTree += OnAttachedToVisualTree;
        DetachedFromVisualTree += OnDetachedFromVisualTree;
        _initialized = true;
    }

    public void Close()
    {
        CloseSuggestions();
        if (_webView is null)
        {
            return;
        }

        SurfaceHost.Children.Remove(_webView);
        _webView.Close();
        _webView = null;
    }

    public void SetShown(bool shown)
    {
        _shown = shown;
        _webView?.SetShown(shown && !_tab.IsHome);
        if (!shown)
        {
            CloseSuggestions();
        }
    }

    public void Prewarm()
    {
        var host = EnsureWebView();
        if (_tab.IsHome)
        {
            // The controller starts on about:blank; keep it hidden behind the home page.
            host.SetShown(false);
        }
    }

    private void OnAttachedToVisualTree(object? sender, VisualTreeAttachmentEventArgs eventArgs)
    {
        if (TopLevel.GetTopLevel(this) is { } top)
        {
            if (_topLevel is not null)
            {
                _topLevel.RemoveHandler(PointerPressedEvent, OnTopLevelPointerPressed);
            }

            _topLevel = top;
            top.AddHandler(
                PointerPressedEvent,
                OnTopLevelPointerPressed,
                RoutingStrategies.Tunnel,
                handledEventsToo: true);
        }

        var captureUrl = Environment.GetEnvironmentVariable("KL_GUI_CAPTURE_URL");
        if (!string.IsNullOrWhiteSpace(captureUrl) && _tab.IsHome)
        {
            AddressBox.Text = captureUrl;
            SubmitAddress();
        }
    }

    private void OnDetachedFromVisualTree(object? sender, VisualTreeAttachmentEventArgs eventArgs)
    {
        if (_topLevel is not null)
        {
            _topLevel.RemoveHandler(PointerPressedEvent, OnTopLevelPointerPressed);
            _topLevel = null;
        }

        CloseSuggestions();
    }

    private void OnAddressPointerPressed(object? sender, PointerPressedEventArgs eventArgs) => Prewarm();

    private void OnTopLevelPointerPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (!AddressSuggestionsPopup.IsOpen)
        {
            return;
        }

        if (eventArgs.Source is Visual source
            && (ReferenceEquals(source, AddressBorder) || AddressBorder.IsVisualAncestorOf(source)))
        {
            return;
        }

        CloseSuggestions();
    }

    private void OnAddressTextChanged(object? sender, TextChangedEventArgs eventArgs)
    {
        if (_initialized is false || _suppressSuggestions)
        {
            return;
        }

        RefreshSuggestions();
    }

    private void RefreshSuggestions()
    {
        if (!AddressBox.IsFocused)
        {
            CloseSuggestions();
            return;
        }

        var input = AddressBox.Text?.Trim() ?? string.Empty;
        _suggestions.Clear();
        AddressSuggestionItems.Children.Clear();
        _suggestionIndex = -1;
        if (input.Length == 0)
        {
            AddressSuggestionsPopup.IsOpen = false;
            return;
        }

        _suggestions.AddRange(BrowserSuggestionRules.Build(
            input,
            BrowserRecents.Snapshot(),
            _workspacePath()));
        foreach (var suggestion in _suggestions)
        {
            AddressSuggestionItems.Children.Add(BuildSuggestionRow(suggestion, input));
        }

        if (_suggestions.Count == 0)
        {
            AddressSuggestionsPopup.IsOpen = false;
            return;
        }

        AddressSuggestionsCard.Width = Math.Clamp(AddressBorder.Bounds.Width, 360, 430);
        AddressSuggestionsPopup.IsOpen = true;
    }

    private Button BuildSuggestionRow(BrowserSuggestion suggestion, string query)
    {
        var label = new HighlightTextBlock
        {
            Text = suggestion.Label,
            HighlightQuery = query,
            FontSize = 13,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center
        };
        var detail = new TextBlock
        {
            Text = suggestion.Detail,
            FontSize = 11,
            Foreground = Application.Current?.FindResource("TextCaption") as IBrush,
            Margin = new Thickness(8, 0, 0, 0),
            VerticalAlignment = VerticalAlignment.Center
        };
        var layout = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto") };
        Grid.SetColumn(label, 0);
        Grid.SetColumn(detail, 1);
        layout.Children.Add(label);
        layout.Children.Add(detail);

        var row = new Button { Content = layout, Tag = suggestion };
        row.Classes.Add("browser-suggest-row");
        row.Click += (_, _) => CommitSuggestion(suggestion);
        return row;
    }

    private void MoveSuggestion(int delta)
    {
        if (_suggestions.Count == 0)
        {
            return;
        }

        _suggestionIndex = _suggestionIndex < 0
            ? (delta > 0 ? 0 : _suggestions.Count - 1)
            : (_suggestionIndex + delta + _suggestions.Count) % _suggestions.Count;
        ApplySuggestionSelection();
    }

    private void ApplySuggestionSelection()
    {
        for (var index = 0; index < AddressSuggestionItems.Children.Count; index++)
        {
            if (AddressSuggestionItems.Children[index] is Button row)
            {
                row.Classes.Set("selected", index == _suggestionIndex);
            }
        }

        if (_suggestionIndex >= 0 && _suggestionIndex < AddressSuggestionItems.Children.Count)
        {
            AddressSuggestionItems.Children[_suggestionIndex].BringIntoView();
        }
    }

    private void CommitSuggestion(BrowserSuggestion suggestion)
    {
        var displayAddress = suggestion.Kind == BrowserSuggestionKind.Search ? suggestion.Text : null;
        CloseSuggestions();
        Navigate(suggestion.Uri, displayAddress);
        AddressBox.Focus();
    }

    private void CloseSuggestions()
    {
        AddressSuggestionsPopup.IsOpen = false;
        _suggestionIndex = -1;
        AddressSuggestionItems.Children.Clear();
        _suggestions.Clear();
    }

    private void OnAddressKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        if (_suggestions.Count > 0)
        {
            switch (eventArgs.Key)
            {
                case Key.Down:
                    MoveSuggestion(1);
                    eventArgs.Handled = true;
                    return;
                case Key.Up:
                    MoveSuggestion(-1);
                    eventArgs.Handled = true;
                    return;
                case Key.Enter when _suggestionIndex >= 0:
                    CommitSuggestion(_suggestions[_suggestionIndex]);
                    eventArgs.Handled = true;
                    return;
                case Key.Escape:
                    CloseSuggestions();
                    eventArgs.Handled = true;
                    return;
            }
        }

        if (eventArgs.Key == Key.Escape)
        {
            AddressBox.Text = _tab.Address;
            AddressBox.Focus();
            eventArgs.Handled = true;
            return;
        }

        if (eventArgs.Key == Key.Tab)
        {
            CloseSuggestions();
            return;
        }

        if (eventArgs.Key != Key.Enter)
        {
            return;
        }

        eventArgs.Handled = true;
        CloseSuggestions();
        SubmitAddress();
    }

    private void SubmitAddress()
    {
        var typed = AddressBox.Text?.Trim() ?? string.Empty;
        if (BrowserAddress.Parse(typed, _workspacePath()) is not { } target)
        {
            return;
        }

        Navigate(target.Uri, target.Kind == BrowserTargetKind.Search ? typed : null);
    }

    private void Navigate(Uri uri, string? displayAddress)
    {
        _suppressSuggestions = true;
        try
        {
            AddressBox.Text = displayAddress ?? uri.AbsoluteUri;
            CloseSuggestions();
            ErrorPanel.IsVisible = false;
            _tab.IsLoading = true;
            _tab.Navigate(uri, displayAddress);
            var host = EnsureWebView();
            host.Navigate(uri);
            host.SetShown(_shown);
        }
        finally
        {
            // The Address binding update can arrive after Navigate returns.
            Dispatcher.UIThread.Post(
                () => _suppressSuggestions = false,
                DispatcherPriority.Background);
        }
    }

    private WebViewHost EnsureWebView()
    {
        if (_webView is not null)
        {
            return _webView;
        }

        var host = new WebViewHost();
        host.TitleChanged += title =>
        {
            _tab.PageTitle = title;
            BrowserRecents.Remember(_tab.Url?.AbsoluteUri, title);
        };
        host.AddressChanged += source =>
        {
            if (!AddressBox.IsFocused && !string.IsNullOrEmpty(source))
            {
                _tab.Address = source;
            }

            BrowserRecents.Remember(source, _tab.PageTitle);
        };
        host.LoadingChanged += loading =>
        {
            _tab.IsLoading = loading;
            if (loading)
            {
                CloseSuggestions();
            }
        };
        host.Failed += error =>
        {
            _tab.IsLoading = false;
            if (_tab.IsHome)
            {
                return;
            }

            host.SetShown(false);
            ErrorText.Text = error;
            ErrorPanel.IsVisible = true;
        };
        SurfaceHost.Children.Add(host);
        host.SetShown(false);
        _webView = host;
        return host;
    }

    private void OnOpenTerminalClicked(object? sender, RoutedEventArgs eventArgs) => _openTerminal();

    private void OnOpenExternalClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_tab.Url is not { } url)
        {
            return;
        }

        Process.Start(new ProcessStartInfo { FileName = url.AbsoluteUri, UseShellExecute = true });
    }
}
