using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    public string ReasoningEffort
    {
        get => _reasoningEffort;
        private set
        {
            if (SetProperty(ref _reasoningEffort, value))
            {
                OnPropertyChanged(nameof(ReasoningEffortLabel));
                OnPropertyChanged(nameof(HasReasoningEffort));
                RaiseReasoningDisplay();
                OnPropertyChanged(nameof(IsReasoningDefault));
                OnPropertyChanged(nameof(IsReasoningLow));
                OnPropertyChanged(nameof(IsReasoningMedium));
                OnPropertyChanged(nameof(IsReasoningHigh));
            }
        }
    }

    public string ReasoningEffortLabel =>
        ReasoningEffortOptions.FirstOrDefault(option => option.Id == _reasoningEffort)?.Label ?? "default";

    /// <summary>Live value while the slider thumb is being dragged.</summary>
    public string ReasoningEffortDisplayLabel =>
        ComposerReasoningEffortOptions.FirstOrDefault(
                option => option.Id == (_reasoningEffortPreview ?? _composerReasoningEffort))
            ?.Label ?? "default";

    /// <summary>Effort text colour: accent blue at the lowest tier, purple at the top.</summary>
    public IBrush ReasoningEffortBrush
    {
        get
        {
            var id = _reasoningEffortPreview ?? _composerReasoningEffort;
            var index = 0;
            for (var i = 0; i < ComposerReasoningEffortOptions.Count; i++)
            {
                if (ComposerReasoningEffortOptions[i].Id == id)
                {
                    index = i;
                    break;
                }
            }
            var count = ComposerReasoningEffortOptions.Count;
            var fraction = count > 1 ? index / (count - 1.0) : 0;
            return new SolidColorBrush(LerpColor(
                Color.Parse(AccentColorHex),
                ReasoningPurple,
                Math.Pow(Math.Clamp(fraction, 0, 1), 0.8)));
        }
    }

    /// <summary>Slider fill / effort label purple for the current theme.</summary>
    public Color ReasoningPurple =>
        _isLightTheme ? Color.Parse("#7C3AED") : Color.Parse("#9333EA");

    private static Color LerpColor(Color from, Color to, double t) => Color.FromArgb(
        Lerp(from.A, to.A, t),
        Lerp(from.R, to.R, t),
        Lerp(from.G, to.G, t),
        Lerp(from.B, to.B, t));

    private static byte Lerp(byte from, byte to, double t) =>
        (byte)Math.Round(from + (to - from) * t);

    /// <summary>True while the composer effort flyout is open; the chip shows its action label.</summary>
    public bool IsComposerEffortFlyoutOpen
    {
        get => _isComposerEffortFlyoutOpen;
        set => SetProperty(ref _isComposerEffortFlyoutOpen, value);
    }

    /// <summary>Settings ComboBox index: default/low/medium/high, mapping 0-3.</summary>
    public int ReasoningEffortIndex
    {
        get
        {
            var index = 0;
            for (var i = 0; i < ReasoningEffortOptions.Count; i++)
            {
                if (ReasoningEffortOptions[i].Id == _reasoningEffort)
                {
                    index = i;
                    break;
                }
            }
            return index;
        }
        set
        {
            if (value < 0 || value >= ReasoningEffortOptions.Count)
            {
                return;
            }
            var id = ReasoningEffortOptions[value].Id;
            if (id == _reasoningEffort)
            {
                return;
            }
            _ = SetReasoningEffortAsync(id);
        }
    }

    public void PreviewReasoningEffort(string effort)
    {
        if (string.Equals(_reasoningEffortPreview, effort, StringComparison.Ordinal))
        {
            return;
        }

        _reasoningEffortPreview = effort;
        RaiseReasoningDisplay();
    }

    public void ClearReasoningEffortPreview()
    {
        if (_reasoningEffortPreview is null)
        {
            return;
        }

        _reasoningEffortPreview = null;
        RaiseReasoningDisplay();
    }

    private void RaiseReasoningDisplay()
    {
        OnPropertyChanged(nameof(ReasoningEffortDisplayLabel));
        OnPropertyChanged(nameof(ReasoningEffortBrush));
    }

    public bool HasReasoningEffort =>
        !string.Equals(_composerReasoningEffort, "default", StringComparison.Ordinal);

    public bool WebSearch
    {
        get => _webSearch;
        set
        {
            if (_webSearch == value)
            {
                return;
            }
            if (_loadingAgentSettings)
            {
                _webSearch = value;
                OnPropertyChanged();
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { web_search = value },
                previous: _webSearch,
                apply: applied =>
                {
                    if (_webSearch != applied)
                    {
                        _webSearch = applied;
                        OnPropertyChanged();
                    }
                },
                requested: value,
                read: () => _webSearch);
        }
    }

    public bool NetworkAccess
    {
        get => _networkAccess;
        set
        {
            if (_networkAccess == value)
            {
                return;
            }
            if (_loadingAgentSettings)
            {
                _networkAccess = value;
                OnPropertyChanged();
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { network_access = value },
                previous: _networkAccess,
                apply: applied =>
                {
                    if (_networkAccess != applied)
                    {
                        _networkAccess = applied;
                        OnPropertyChanged(nameof(NetworkAccess));
                    }
                },
                requested: value,
                read: () => _networkAccess);
        }
    }

    public bool MemoryEnabled
    {
        get => _memoryEnabled;
        set
        {
            if (_memoryEnabled == value)
            {
                return;
            }
            if (_loadingAgentSettings)
            {
                _memoryEnabled = value;
                OnPropertyChanged();
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { memory_enabled = value },
                previous: _memoryEnabled,
                apply: applied =>
                {
                    if (_memoryEnabled != applied)
                    {
                        _memoryEnabled = applied;
                        OnPropertyChanged(nameof(MemoryEnabled));
                    }
                },
                requested: value,
                read: () => _memoryEnabled);
        }
    }

    public bool PluginsEnabled
    {
        get => _pluginsEnabled;
        set
        {
            if (_pluginsEnabled == value)
            {
                return;
            }
            if (_loadingAgentSettings)
            {
                _pluginsEnabled = value;
                OnPropertyChanged();
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { plugins_enabled = value },
                previous: _pluginsEnabled,
                apply: applied =>
                {
                    if (_pluginsEnabled != applied)
                    {
                        _pluginsEnabled = applied;
                        OnPropertyChanged(nameof(PluginsEnabled));
                    }
                },
                requested: value,
                read: () => _pluginsEnabled);
        }
    }

    public int OutputVerbosityIndex
    {
        get => _outputVerbosity switch { "concise" => 1, "detailed" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "concise", 2 => "detailed", _ => "default" };
            if (_outputVerbosity == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { output_verbosity = id },
                previous: _outputVerbosity,
                requested: id,
                apply: applied =>
                {
                    if (_outputVerbosity != applied)
                    {
                        _outputVerbosity = applied;
                        OnPropertyChanged(nameof(OutputVerbosityIndex));
                    }
                },
                read: () => _outputVerbosity);
        }
    }

    public int ReasoningSummaryIndex
    {
        get => _reasoningSummary switch { "off" => 1, "detailed" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "off", 2 => "detailed", _ => "auto" };
            if (_reasoningSummary == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { reasoning_summary = id },
                previous: _reasoningSummary,
                requested: id,
                apply: applied =>
                {
                    if (_reasoningSummary != applied)
                    {
                        _reasoningSummary = applied;
                        OnPropertyChanged(nameof(ReasoningSummaryIndex));
                    }
                },
                read: () => _reasoningSummary);
        }
    }

    public int PersonalStyleIndex
    {
        get => _personalStyle switch { "friendly" => 1, "professional" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "friendly", 2 => "professional", _ => "default" };
            if (_personalStyle == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { personal_style = id },
                previous: _personalStyle,
                requested: id,
                apply: applied =>
                {
                    if (_personalStyle != applied)
                    {
                        _personalStyle = applied;
                        OnPropertyChanged(nameof(PersonalStyleIndex));
                    }
                },
                read: () => _personalStyle);
        }
    }

    public int WarmthIndex
    {
        get => _warmth switch { "low" => 1, "high" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "low", 2 => "high", _ => "default" };
            if (_warmth == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { warmth = id },
                previous: _warmth,
                requested: id,
                apply: applied =>
                {
                    if (_warmth != applied)
                    {
                        _warmth = applied;
                        OnPropertyChanged(nameof(WarmthIndex));
                    }
                },
                read: () => _warmth);
        }
    }

    public int EnthusiasmIndex
    {
        get => _enthusiasm switch { "low" => 1, "high" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "low", 2 => "high", _ => "default" };
            if (_enthusiasm == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { enthusiasm = id },
                previous: _enthusiasm,
                requested: id,
                apply: applied =>
                {
                    if (_enthusiasm != applied)
                    {
                        _enthusiasm = applied;
                        OnPropertyChanged(nameof(EnthusiasmIndex));
                    }
                },
                read: () => _enthusiasm);
        }
    }

    public int EmojiIndex
    {
        get => _emojiUsage switch { "less" => 1, "more" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "less", 2 => "more", _ => "default" };
            if (_emojiUsage == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { emoji_usage = id },
                previous: _emojiUsage,
                requested: id,
                apply: applied =>
                {
                    if (_emojiUsage != applied)
                    {
                        _emojiUsage = applied;
                        OnPropertyChanged(nameof(EmojiIndex));
                    }
                },
                read: () => _emojiUsage);
        }
    }

    public int VisualAnswersIndex
    {
        get => _visualAnswers switch { "off" => 1, "on" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "off", 2 => "on", _ => "default" };
            if (_visualAnswers == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { visual_answers = id },
                previous: _visualAnswers,
                requested: id,
                apply: applied =>
                {
                    if (_visualAnswers != applied)
                    {
                        _visualAnswers = applied;
                        OnPropertyChanged(nameof(VisualAnswersIndex));
                    }
                },
                read: () => _visualAnswers);
        }
    }

    public int HeadingStyleIndex
    {
        get => _headingStyle switch { "concise" => 1, "detailed" => 2, _ => 0 };
        set
        {
            if (_loadingAgentSettings)
            {
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            var id = value switch { 1 => "concise", 2 => "detailed", _ => "default" };
            if (_headingStyle == id)
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { heading_style = id },
                previous: _headingStyle,
                requested: id,
                apply: applied =>
                {
                    if (_headingStyle != applied)
                    {
                        _headingStyle = applied;
                        OnPropertyChanged(nameof(HeadingStyleIndex));
                    }
                },
                read: () => _headingStyle);
        }
    }

    public bool QuickAnswers
    {
        get => _quickAnswers;
        set
        {
            if (_quickAnswers == value)
            {
                return;
            }
            if (_loadingAgentSettings)
            {
                _quickAnswers = value;
                OnPropertyChanged();
                return;
            }
            if (!EnsureCanWriteCore())
            {
                return;
            }
            _ = SaveAgentSettingAsync(
                new { quick_answers = value },
                previous: _quickAnswers,
                apply: applied =>
                {
                    if (_quickAnswers != applied)
                    {
                        _quickAnswers = applied;
                        OnPropertyChanged(nameof(QuickAnswers));
                    }
                },
                requested: value,
                read: () => _quickAnswers);
        }
    }

    public string CustomInstructionsDraft
    {
        get => _customInstructionsDraft;
        set
        {
            if (_customInstructionsDraft == value)
            {
                return;
            }
            _customInstructionsDraft = value;
            OnPropertyChanged();
        }
    }

    public async Task SaveCustomInstructionsAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        var draft = _customInstructionsDraft;
        await SaveAgentSettingAsync(
            new { custom_instructions = draft },
            previous: draft,
            requested: draft,
            read: () => _customInstructionsDraft,
            apply: _ => { }).ConfigureAwait(true);
    }

    private async Task SaveAgentSettingAsync<T>(
        object patch,
        T previous,
        T requested,
        Func<T> read,
        Action<T> apply)
    {
        if (_loadingAgentSettings)
        {
            return;
        }
        if (!EnsureCanWriteCore())
        {
            return;
        }

        apply(requested);
        try
        {
            await _core.SetAgentConfigAsync(patch, CancellationToken.None).ConfigureAwait(true);
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or FileNotFoundException)
        {
            // Only roll back the value this write installed; a newer selection stays visible.
            if (EqualityComparer<T>.Default.Equals(read(), requested))
            {
                apply(previous);
            }
            ReportError(Loc.F("保存设置失败：{0}", (error.Message)));
        }
    }

    public bool IsReasoningDefault => string.Equals(_reasoningEffort, "default", StringComparison.Ordinal);
    public bool IsReasoningLow => string.Equals(_reasoningEffort, "low", StringComparison.Ordinal);
    public bool IsReasoningMedium => string.Equals(_reasoningEffort, "medium", StringComparison.Ordinal);
    public bool IsReasoningHigh => string.Equals(_reasoningEffort, "high", StringComparison.Ordinal);

    public bool IsPermissionFull =>
        string.Equals(_state.PermissionMode, "full", StringComparison.Ordinal);

    public bool IsPermissionAuto =>
        string.Equals(_state.PermissionMode, "auto", StringComparison.Ordinal);

    public bool IsPermissionAsk =>
        string.Equals(_state.PermissionMode, "ask", StringComparison.Ordinal);

    private bool _showFullAccessWarning;

    /// <summary>Warning card shown right after switching into 完全访问.</summary>
    public bool ShowFullAccessWarning =>
        _showFullAccessWarning && IsPermissionFull && !_state.FullAccessWarningDismissed;

    public void DismissFullAccessWarning(bool forever)
    {
        _showFullAccessWarning = false;
        if (forever)
        {
            _state.FullAccessWarningDismissed = true;
            SaveState();
        }
        OnPropertyChanged(nameof(ShowFullAccessWarning));
    }

    private const int MaxAgentsFileCharacters = 64 * 1024;
    private bool _isAgentsEditorOpen;
    private string _agentsDraft = string.Empty;
    private string _agentsStatus = string.Empty;

    public bool IsAgentsEditorOpen
    {
        get => _isAgentsEditorOpen;
        private set => SetProperty(ref _isAgentsEditorOpen, value);
    }

    public string AgentsDraft
    {
        get => _agentsDraft;
        set
        {
            if (SetProperty(ref _agentsDraft, value))
            {
                SetAgentsStatus(string.Empty);
            }
        }
    }

    public string AgentsStatus => _agentsStatus;
    public bool HasAgentsStatus => _agentsStatus.Length > 0;
    public string AgentsPathText => _agentsPath;

    private string _agentsEditorHint = string.Empty;
    public string AgentsEditorHint
    {
        get => _agentsEditorHint;
        private set => SetProperty(ref _agentsEditorHint, value);
    }

    /// <summary>Opens the editor with the global instructions file, if present.</summary>
    public void OpenAgentsEditor() => OpenAgentsEditorAt(
        Path.Combine(_homeDirectory, "AGENTS.md"),
        Loc.T("全局指令会附加到每次请求的系统提示中，保存后下一个回合生效。"));

    /// <summary>Edits the selected project's AGENTS.md; Core reads it for turns in that workspace.</summary>
    public void OpenProjectAgentsEditor(WorkspaceItemViewModel workspace) => OpenAgentsEditorAt(
        Path.Combine(workspace.Path, "AGENTS.md"),
        Loc.F("项目指令会附加到 {0} 的每次请求中，保存后下一个回合生效。", (workspace.Name)));

    private void OpenAgentsEditorAt(string path, string hint)
    {
        _agentsPath = path;
        AgentsEditorHint = hint;
        OnPropertyChanged(nameof(AgentsPathText));
        try
        {
            SetProperty(ref _agentsDraft, File.Exists(_agentsPath) ? File.ReadAllText(_agentsPath) : string.Empty,
                nameof(AgentsDraft));
            SetAgentsStatus(string.Empty);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            SetProperty(ref _agentsDraft, string.Empty, nameof(AgentsDraft));
            SetAgentsStatus(Loc.F("无法读取 AGENTS.md：{0}", (error.Message)));
        }

        IsAgentsEditorOpen = true;
    }

    public void CloseAgentsEditor() => IsAgentsEditorOpen = false;


    /// <summary>Reads Core's reasoning effort and reflects it in the chip + picker.</summary>
    public async Task LoadReasoningEffortAsync()
    {
        try
        {
            ReasoningEffort = await _core.GetReasoningEffortAsync(CancellationToken.None)
                .ConfigureAwait(true);
            RefreshReasoningEffortSelection();
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or FileNotFoundException)
        {
            // Reasoning effort is optional metadata; the chip simply stays at 默认.
        }
    }

    /// <summary>Reads Core's global agent settings for the settings panes.</summary>
    public async Task RefreshAgentSettingsAsync()
    {
        await RefreshAgentPresetsAsync().ConfigureAwait(true);
        try
        {
            var result = await _core.GetAgentConfigAsync(CancellationToken.None).ConfigureAwait(true);
            if (result.ValueKind != JsonValueKind.Object)
            {
                return;
            }

            _loadingAgentSettings = true;
            try
            {
                if (JsonRead.TryGetBool(result, "web_search", out var webSearch))
                {
                    WebSearch = webSearch;
                }
                if (JsonRead.TryGetBool(result, "network_access", out var networkAccess))
                {
                    NetworkAccess = networkAccess;
                }
                if (JsonRead.TryGetBool(result, "memory_enabled", out var memoryEnabled))
                {
                    MemoryEnabled = memoryEnabled;
                }
                if (JsonRead.TryGetBool(result, "plugins_enabled", out var pluginsEnabled))
                {
                    PluginsEnabled = pluginsEnabled;
                }
                if (result.TryGetProperty("output_verbosity", out var verbosity)
                    && verbosity.GetString() is { } verbosityValue)
                {
                    _outputVerbosity = verbosityValue is "concise" or "detailed"
                        ? verbosityValue
                        : "default";
                }
                if (result.TryGetProperty("reasoning_summary", out var summary)
                    && summary.GetString() is { } summaryValue)
                {
                    _reasoningSummary = summaryValue is "off" or "detailed"
                        ? summaryValue
                        : "auto";
                }
                if (result.TryGetProperty("custom_instructions", out var instructions)
                    && instructions.GetString() is { } instructionsValue)
                {
                    CustomInstructionsDraft = instructionsValue;
                }
                if (result.TryGetProperty("personal_style", out var style)
                    && style.GetString() is { } styleValue)
                {
                    _personalStyle = styleValue is "friendly" or "professional"
                        ? styleValue
                        : "default";
                }
                if (result.TryGetProperty("warmth", out var warmth)
                    && warmth.GetString() is { } warmthValue)
                {
                    _warmth = warmthValue is "low" or "high" ? warmthValue : "default";
                }
                if (result.TryGetProperty("enthusiasm", out var enthusiasm)
                    && enthusiasm.GetString() is { } enthusiasmValue)
                {
                    _enthusiasm = enthusiasmValue is "low" or "high" ? enthusiasmValue : "default";
                }
                if (result.TryGetProperty("emoji_usage", out var emoji)
                    && emoji.GetString() is { } emojiValue)
                {
                    _emojiUsage = emojiValue is "less" or "more" ? emojiValue : "default";
                }
                if (result.TryGetProperty("visual_answers", out var visual)
                    && visual.GetString() is { } visualValue)
                {
                    _visualAnswers = visualValue is "off" or "on" ? visualValue : "default";
                }
                if (result.TryGetProperty("heading_style", out var heading)
                    && heading.GetString() is { } headingValue)
                {
                    _headingStyle = headingValue is "concise" or "detailed"
                        ? headingValue
                        : "default";
                }
                if (JsonRead.TryGetBool(result, "quick_answers", out var quickAnswers))
                {
                    _quickAnswers = quickAnswers;
                }
            }
            finally
            {
                _loadingAgentSettings = false;
            }

            OnPropertyChanged(nameof(OutputVerbosityIndex));
            OnPropertyChanged(nameof(ReasoningSummaryIndex));
            OnPropertyChanged(nameof(PersonalStyleIndex));
            OnPropertyChanged(nameof(WarmthIndex));
            OnPropertyChanged(nameof(EnthusiasmIndex));
            OnPropertyChanged(nameof(EmojiIndex));
            OnPropertyChanged(nameof(VisualAnswersIndex));
            OnPropertyChanged(nameof(HeadingStyleIndex));
            OnPropertyChanged(nameof(QuickAnswers));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or FileNotFoundException)
        {
            // Settings stay at their last known values when Core is unavailable.
        }
    }

    /// <summary>Applies a reasoning effort through Core and updates the picker.</summary>
    public async Task SetReasoningEffortAsync(string effort)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        try
        {
            ReasoningEffort = await _core.SetReasoningEffortAsync(effort, CancellationToken.None)
                .ConfigureAwait(true);
            RefreshReasoningEffortSelection();
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or FileNotFoundException)
        {
            ReportError(Loc.F("切换推理强度失败：{0}", (error.Message)));
        }
    }

    private void RefreshReasoningEffortSelection()
    {
        foreach (var option in ReasoningEffortOptions)
        {
            option.IsSelected = string.Equals(option.Id, _reasoningEffort, StringComparison.Ordinal);
        }
        OnPropertyChanged(nameof(ReasoningEffortIndex));
    }
}
