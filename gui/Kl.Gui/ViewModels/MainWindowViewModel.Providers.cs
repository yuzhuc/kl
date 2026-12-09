using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    public ObservableCollection<ProviderCardRow> ProviderCards { get; } = [];

    public bool HasProviderCards => ProviderCards.Count > 0;

    public bool ShowNoProviderCards => !HasProviderCards;

    public string ProviderSummaryText => ProviderCards.Count == 0
        ? Loc.T("尚未接入模型提供商。")
        : Loc.F("已接入 {0} 个提供商 · 支持同时启用多个模型提供商", (ProviderCards.Count));

    private string _providerStatusText = string.Empty;
    public string ProviderStatusText
    {
        get => _providerStatusText;
        private set
        {
            if (SetProperty(ref _providerStatusText, value))
            {
                OnPropertyChanged(nameof(HasProviderStatus));
            }
        }
    }

    public bool HasProviderStatus => ProviderStatusText.Length > 0;

    private bool _isProviderFormOpen;
    public bool IsProviderFormOpen
    {
        get => _isProviderFormOpen;
        private set => SetProperty(ref _isProviderFormOpen, value);
    }

    private string _providerDraftName = string.Empty;
    public string ProviderDraftName
    {
        get => _providerDraftName;
        set => SetProperty(ref _providerDraftName, value);
    }

    private string _providerDraftNote = string.Empty;
    public string ProviderDraftNote
    {
        get => _providerDraftNote;
        set => SetProperty(ref _providerDraftNote, value);
    }

    private string _providerDraftWebsite = string.Empty;
    public string ProviderDraftWebsite
    {
        get => _providerDraftWebsite;
        set => SetProperty(ref _providerDraftWebsite, value);
    }

    private string _providerDraftChatUrl = string.Empty;
    public string ProviderDraftChatUrl
    {
        get => _providerDraftChatUrl;
        set => SetProperty(ref _providerDraftChatUrl, value);
    }

    private string _providerDraftAnthropicUrl = string.Empty;
    public string ProviderDraftAnthropicUrl
    {
        get => _providerDraftAnthropicUrl;
        set => SetProperty(ref _providerDraftAnthropicUrl, value);
    }

    private string _providerDraftResponsesUrl = string.Empty;
    public string ProviderDraftResponsesUrl
    {
        get => _providerDraftResponsesUrl;
        set => SetProperty(ref _providerDraftResponsesUrl, value);
    }

    private string _providerDraftApiKey = string.Empty;
    public string ProviderDraftApiKey
    {
        get => _providerDraftApiKey;
        set => SetProperty(ref _providerDraftApiKey, value);
    }

    private int _providerChatSuffixIndex = 1;
    public int ProviderChatSuffixIndex
    {
        get => _providerChatSuffixIndex;
        set => SetProperty(ref _providerChatSuffixIndex, value);
    }

    private int _providerAnthropicSuffixIndex = 1;
    public int ProviderAnthropicSuffixIndex
    {
        get => _providerAnthropicSuffixIndex;
        set => SetProperty(ref _providerAnthropicSuffixIndex, value);
    }

    private int _providerResponsesSuffixIndex = 1;
    public int ProviderResponsesSuffixIndex
    {
        get => _providerResponsesSuffixIndex;
        set => SetProperty(ref _providerResponsesSuffixIndex, value);
    }

    private bool _providerChatProtocolEnabled = true;
    public bool ProviderChatProtocolEnabled
    {
        get => _providerChatProtocolEnabled;
        set => SetProperty(ref _providerChatProtocolEnabled, value);
    }

    private bool _providerAnthropicProtocolEnabled;
    public bool ProviderAnthropicProtocolEnabled
    {
        get => _providerAnthropicProtocolEnabled;
        set => SetProperty(ref _providerAnthropicProtocolEnabled, value);
    }

    private bool _providerResponsesProtocolEnabled;
    public bool ProviderResponsesProtocolEnabled
    {
        get => _providerResponsesProtocolEnabled;
        set => SetProperty(ref _providerResponsesProtocolEnabled, value);
    }

    private string _providerFormStatus = string.Empty;
    public string ProviderFormStatus
    {
        get => _providerFormStatus;
        private set
        {
            if (SetProperty(ref _providerFormStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderFormStatus));
            }
        }
    }

    public bool HasProviderFormStatus => ProviderFormStatus.Length > 0;

    private bool _isProviderDetailOpen;
    public bool IsProviderDetailOpen
    {
        get => _isProviderDetailOpen;
        private set
        {
            if (SetProperty(ref _isProviderDetailOpen, value))
            {
                OnPropertyChanged(nameof(IsProviderListOpen));
            }
        }
    }

    public bool IsProviderListOpen => !IsProviderDetailOpen;

    private ProviderCardRow? _detailProvider;
    public string ProviderDetailName => _detailProvider?.Name ?? string.Empty;
    public string ProviderDetailId => _detailProvider?.Id ?? string.Empty;
    public string ProviderDetailNote => _detailProvider?.Note ?? string.Empty;
    public string ProviderDetailWebsite => _detailProvider?.Website ?? string.Empty;
    public bool HasProviderDetailNote => !string.IsNullOrWhiteSpace(ProviderDetailNote);
    public bool HasProviderDetailWebsite => !string.IsNullOrWhiteSpace(ProviderDetailWebsite);
    public Avalonia.Layout.Orientation ProviderDetailHeaderOrientation =>
        HasProviderDetailWebsite
            ? Avalonia.Layout.Orientation.Horizontal
            : Avalonia.Layout.Orientation.Vertical;
    public string ProviderDetailKeyStatus =>
        _detailProvider?.KeyConfigured == true ? Loc.T("API Key 已配置") : Loc.T("API Key 未配置");

    private string _providerDetailStatus = string.Empty;
    public string ProviderDetailStatus
    {
        get => _providerDetailStatus;
        private set
        {
            if (SetProperty(ref _providerDetailStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderDetailStatus));
            }
        }
    }

    public bool HasProviderDetailStatus => ProviderDetailStatus.Length > 0;

    private string _providerConnectionStatus = string.Empty;
    public string ProviderConnectionStatus
    {
        get => _providerConnectionStatus;
        private set
        {
            if (SetProperty(ref _providerConnectionStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderConnectionStatus));
            }
        }
    }

    public bool HasProviderConnectionStatus => ProviderConnectionStatus.Length > 0;

    private bool _isProviderDeleteConfirmOpen;
    public bool IsProviderDeleteConfirmOpen
    {
        get => _isProviderDeleteConfirmOpen;
        private set => SetProperty(ref _isProviderDeleteConfirmOpen, value);
    }

    public ObservableCollection<ProviderModelRow> ProviderModels { get; } = [];
    public bool HasProviderModels => ProviderModels.Count > 0;
    public bool ShowNoProviderModels => !HasProviderModels;

    private string _editingProviderId = string.Empty;

    private string _providerEditName = string.Empty;
    public string ProviderEditName
    {
        get => _providerEditName;
        set => SetProperty(ref _providerEditName, value);
    }

    private string _providerEditNote = string.Empty;
    public string ProviderEditNote
    {
        get => _providerEditNote;
        set => SetProperty(ref _providerEditNote, value);
    }

    private string _providerEditWebsite = string.Empty;
    public string ProviderEditWebsite
    {
        get => _providerEditWebsite;
        set => SetProperty(ref _providerEditWebsite, value);
    }

    private string _providerEditStatus = string.Empty;
    public string ProviderEditStatus
    {
        get => _providerEditStatus;
        private set
        {
            if (SetProperty(ref _providerEditStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderEditStatus));
            }
        }
    }

    public bool HasProviderEditStatus => ProviderEditStatus.Length > 0;

    public void OpenProviderDetail(ProviderCardRow provider)
    {
        _detailProvider = provider;
        _editingProviderId = provider.Id.ToLowerInvariant();
        ProviderEditName = provider.Name;
        ProviderEditNote = provider.Note;
        ProviderEditWebsite = provider.Website;
        ProviderEditStatus = string.Empty;
        ProviderDetailStatus = string.Empty;
        ProviderDetailApiKey = string.Empty;
        IsProviderDeleteConfirmOpen = false;
        ProviderModels.Clear();
        foreach (var model in provider.Models)
        {
            ProviderModels.Add(new ProviderModelRow(
                model.Model,
                NormalizeModelProtocol(model.Protocol),
                model.Url,
                model.ContextWindow,
                model.CompactThreshold,
                model.MaxOutputTokens,
                model.Enabled,
                model.ReasoningEffort,
                model.ReasoningEfforts.Count > 0 ? model.ReasoningEfforts : DefaultReasoningLevels,
                model.Name));
        }

        LoadProviderConnections(provider);
        CloseProviderModelForm();
        IsProviderFormOpen = false;
        NotifyProviderModelsChanged();
        NotifyProviderDetailChanged();
        IsProviderDetailOpen = true;
    }

    public void CloseProviderDetail()
    {
        IsProviderDetailOpen = false;
        _detailProvider = null;
        _editingProviderId = string.Empty;
        ProviderEditStatus = string.Empty;
        ProviderDetailStatus = string.Empty;
        ProviderConnectionStatus = string.Empty;
        ProviderDetailApiKey = string.Empty;
        IsProviderDeleteConfirmOpen = false;
        ProviderModels.Clear();
        CloseProviderModelForm();
        NotifyProviderModelsChanged();
        NotifyProviderDetailChanged();
    }

    /// <summary>Fills the detail form with each protocol's complete request URL.</summary>
    private void LoadProviderConnections(ProviderCardRow provider)
    {
        string Find(string protocol)
        {
            if (provider.Protocols.TryGetValue(protocol, out var url)
                && !string.IsNullOrWhiteSpace(url))
            {
                return url.Trim();
            }

            return provider.Models.FirstOrDefault(model =>
                string.Equals(model.Protocol, protocol, StringComparison.OrdinalIgnoreCase)
                && !string.IsNullOrWhiteSpace(model.Url))?.Url ?? string.Empty;
        }

        var chat = Find("openai-chat");
        var anthropic = Find("anthropic");
        var responses = Find("openai-responses");

        // 详情页直接编辑完整地址；suffix 置 0 让保存时原样写入。
        ProviderDraftChatUrl = chat;
        ProviderChatSuffixIndex = 0;
        ProviderChatProtocolEnabled = chat.Length > 0;

        ProviderDraftAnthropicUrl = anthropic;
        ProviderAnthropicSuffixIndex = 0;
        ProviderAnthropicProtocolEnabled = anthropic.Length > 0;

        ProviderDraftResponsesUrl = responses;
        ProviderResponsesSuffixIndex = 0;
        ProviderResponsesProtocolEnabled = responses.Length > 0;

        ProviderConnectionStatus = string.Empty;
    }

    /// <summary>Writes the detail page's protocol URLs without changing its models.</summary>
    public async Task SaveProviderConnectionAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        var provider = _detailProvider;
        if (provider is null)
        {
            ProviderConnectionStatus = Loc.T("请先打开一个提供商。");
            return;
        }

        var models = ProviderModels.ToList();
        var protocols = new Dictionary<string, string?>();
        bool AddProtocol(string key, string url, bool enabled, string label)
        {
            if (!enabled)
            {
                return true;
            }

            url = url.Trim();
            if (url.Length == 0)
            {
                ProviderConnectionStatus = Loc.F("请填写 {0} 的请求地址。", (label));
                return false;
            }

            if (!Uri.TryCreate(url, UriKind.Absolute, out var uri)
                || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
            {
                ProviderConnectionStatus = Loc.F("{0} 的请求地址必须是完整的 http:// 或 https:// 地址。", (label));
                return false;
            }

            protocols[key] = url;
            return true;
        }

        if (!AddProtocol("openai-chat", ProviderChatEndpoint(), ProviderChatProtocolEnabled, "OpenAI Chat")
            || !AddProtocol("anthropic", ProviderAnthropicEndpoint(), ProviderAnthropicProtocolEnabled, "Anthropic")
            || !AddProtocol("openai-responses", ProviderResponsesEndpoint(), ProviderResponsesProtocolEnabled, "OpenAI Responses"))
        {
            return;
        }
        if (protocols.Count == 0)
        {
            ProviderConnectionStatus = Loc.T("请至少启用一种协议。");
            return;
        }

        var parameters = new Dictionary<string, object?>
        {
            ["id"] = provider.Id,
            ["enabled"] = provider.Enabled,
            ["protocols"] = protocols,
            ["models"] = models.Select(model => new Dictionary<string, object?>
            {
                ["id"] = model.Id,
                ["name"] = model.Name,
                ["protocol"] = model.Protocol,
                ["context_window"] = model.ContextWindow,
                ["compact_threshold"] = model.CompactThreshold,
                ["max_output_tokens"] = model.MaxOutputTokens,
                ["url"] = model.Url,
                ["enabled"] = model.Enabled,
                ["reasoning_effort"] = model.ReasoningEffort,
                ["reasoning_efforts"] = model.ReasoningEfforts
            }).ToArray()
        };

        try
        {
            await _core.UpsertProviderAsync(parameters, CancellationToken.None).ConfigureAwait(true);
            provider.SetProtocols(SavedProtocols(protocols));
            SaveProviderCache();
            if (ReferenceEquals(_detailProvider, provider))
            {
                ProviderConnectionStatus = Loc.T("连接配置已写入 KL Core；重新连接后应用到聊天。");
            }
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            if (ReferenceEquals(_detailProvider, provider))
            {
                ProviderConnectionStatus = Loc.F("保存连接配置失败：{0}", (error.Message));
            }
        }
    }

    public void OpenProviderDeleteConfirm()
    {
        if (_detailProvider is null)
        {
            return;
        }

        ProviderDetailStatus = string.Empty;
        IsProviderDeleteConfirmOpen = true;
    }

    public void CancelProviderDeleteConfirm()
    {
        IsProviderDeleteConfirmOpen = false;
        ProviderDetailStatus = string.Empty;
    }

    /// <summary>Removes the provider from the UI immediately, then confirms with Core.</summary>
    public async Task ConfirmDeleteProviderAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (_detailProvider is null || !IsProviderDeleteConfirmOpen)
        {
            return;
        }

        var id = _detailProvider.Id;
        var rows = ProviderCards
            .Where(card => string.Equals(card.Id, id, StringComparison.OrdinalIgnoreCase))
            .ToList();
        var row = rows.FirstOrDefault();
        var index = row is null ? -1 : ProviderCards.IndexOf(row);

        IsProviderDeleteConfirmOpen = false;
        foreach (var duplicate in rows)
        {
            ProviderCards.Remove(duplicate);
        }

        if (rows.Count > 0)
        {
            NotifyProviderCardsChanged();
        }

        CloseProviderDetail();
        ProviderStatusText = string.Empty;

        try
        {
            await _core.DeleteProviderAsync(id, CancellationToken.None).ConfigureAwait(true);
            var profiles = _state.ProviderProfiles;
            if (profiles is not null && profiles.Remove(id.ToLowerInvariant()))
            {
                SaveState();
            }

            SaveProviderCache();
            await RefreshProvidersAsync(force: true, announce: false).ConfigureAwait(true);
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException
            or OperationCanceledException
            or TimeoutException)
        {
            if (row is not null
                && !ProviderCards.Any(card =>
                    string.Equals(card.Id, id, StringComparison.OrdinalIgnoreCase)))
            {
                ProviderCards.Insert(Math.Clamp(index, 0, ProviderCards.Count), row);
                NotifyProviderCardsChanged();
            }

            ProviderStatusText = Loc.F("无法删除提供商 {0}：{1}", (id), (error.Message));
        }
    }

    private void NotifyProviderDetailChanged()
    {
        OnPropertyChanged(nameof(ProviderDetailName));
        OnPropertyChanged(nameof(ProviderDetailNote));
        OnPropertyChanged(nameof(ProviderDetailWebsite));
        OnPropertyChanged(nameof(HasProviderDetailNote));
        OnPropertyChanged(nameof(HasProviderDetailWebsite));
        OnPropertyChanged(nameof(ProviderDetailHeaderOrientation));
        OnPropertyChanged(nameof(ProviderDetailKeyStatus));
    }

    private void NotifyProviderModelsChanged()
    {
        OnPropertyChanged(nameof(HasProviderModels));
        OnPropertyChanged(nameof(ShowNoProviderModels));
    }

    public bool SaveProviderProfile()
    {
        var name = ProviderEditName.Trim();
        if (name.Length == 0)
        {
            ProviderEditStatus = Loc.T("请填写供应商名称。");
            return false;
        }

        var website = ProviderEditWebsite.Trim();
        if (website.Length > 0
            && (!Uri.TryCreate(website, UriKind.Absolute, out var uri)
                || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps)))
        {
            ProviderEditStatus = Loc.T("官网链接必须是完整的 http:// 或 https:// 地址。");
            return false;
        }

        var note = ProviderEditNote.Trim();
        var profiles = _state.ProviderProfiles ??= [];
        profiles[_editingProviderId] = new ProviderProfileState
        {
            DisplayName = name,
            Note = note,
            Website = website
        };
        SaveState();

        if (ProviderCards.FirstOrDefault(row =>
                string.Equals(row.Id, _editingProviderId, StringComparison.OrdinalIgnoreCase)) is { } row)
        {
            row.Name = name;
            row.Note = note;
            row.Website = website;
        }

        if (_detailProvider is not null)
        {
            _detailProvider.Name = name;
            _detailProvider.Note = note;
            _detailProvider.Website = website;
        }

        ProviderEditStatus = string.Empty;
        ProviderDetailStatus = Loc.F("已保存 {0} 的显示信息。", (name));
        NotifyProviderDetailChanged();
        return true;
    }

    // ----- Provider model management -----

    private ProviderModelRow? _editingProviderModel;
    private bool _isProviderModelFormOpen;
    public bool IsProviderModelFormOpen
    {
        get => _isProviderModelFormOpen;
        private set => SetProperty(ref _isProviderModelFormOpen, value);
    }

    public string ProviderModelFormTitle =>
        _editingProviderModel is null ? Loc.T("添加模型") : Loc.T("编辑模型");

    private string _providerModelDraftName = string.Empty;
    public string ProviderModelDraftName
    {
        get => _providerModelDraftName;
        set => SetProperty(ref _providerModelDraftName, value);
    }

    private string _providerModelDraftId = string.Empty;
    public string ProviderModelDraftId
    {
        get => _providerModelDraftId;
        set => SetProperty(ref _providerModelDraftId, value);
    }

    private int _providerModelProtocolIndex;
    private int _providerModelCustomProtocolIndex;
    public int ProviderModelProtocolIndex
    {
        get => _providerModelProtocolIndex;
        set
        {
            if (!SetProperty(ref _providerModelProtocolIndex, value))
            {
                return;
            }

            if (value is >= 0 and <= 2)
            {
                _providerModelCustomProtocolIndex = value;
                var url = ProviderProtocolUrl(value);
                if (url.Length > 0)
                {
                    ProviderModelDraftUrl = url;
                }
            }
        }
    }

    public ObservableCollection<ReasoningLevelChoice> ProviderModelReasoningLevels { get; } = [];
    public ObservableCollection<string> ProviderModelDefaultReasoningChoices { get; } = [];

    private string _selectedProviderModelDefaultReasoning = string.Empty;
    public string SelectedProviderModelDefaultReasoning
    {
        get => _selectedProviderModelDefaultReasoning;
        set => SetProperty(ref _selectedProviderModelDefaultReasoning, value);
    }

    private static readonly string[] ReasoningLevels =
        ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
    private static readonly string[] DefaultReasoningLevels = ["low", "medium", "high", "max"];

    private string _providerModelDraftUrl = string.Empty;
    public string ProviderModelDraftUrl
    {
        get => _providerModelDraftUrl;
        set => SetProperty(ref _providerModelDraftUrl, value);
    }

    private string _providerModelDraftContextWindow = "128000";
    public string ProviderModelDraftContextWindow
    {
        get => _providerModelDraftContextWindow;
        set => SetProperty(ref _providerModelDraftContextWindow, value);
    }

    private string _providerModelDraftCompactThreshold = "0.8";
    public string ProviderModelDraftCompactThreshold
    {
        get => _providerModelDraftCompactThreshold;
        set => SetProperty(ref _providerModelDraftCompactThreshold, value);
    }

    private string _providerModelDraftMaxOutput = "8192";
    public string ProviderModelDraftMaxOutput
    {
        get => _providerModelDraftMaxOutput;
        set => SetProperty(ref _providerModelDraftMaxOutput, value);
    }

    private string _providerModelFormStatus = string.Empty;
    public string ProviderModelFormStatus
    {
        get => _providerModelFormStatus;
        private set
        {
            if (SetProperty(ref _providerModelFormStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderModelFormStatus));
            }
        }
    }

    public bool HasProviderModelFormStatus => ProviderModelFormStatus.Length > 0;

    public ObservableCollection<string> ProviderFetchedModels { get; } = [];
    public bool HasProviderFetchedModels => ProviderFetchedModels.Count > 0;

    private string _selectedProviderFetchedModel = string.Empty;
    public string SelectedProviderFetchedModel
    {
        get => _selectedProviderFetchedModel;
        set
        {
            if (SetProperty(ref _selectedProviderFetchedModel, value)
                && !string.IsNullOrWhiteSpace(value))
            {
                ProviderModelDraftId = value;
            }
        }
    }

    private bool _isFetchingProviderModels;
    public bool IsFetchingProviderModels
    {
        get => _isFetchingProviderModels;
        private set
        {
            if (SetProperty(ref _isFetchingProviderModels, value))
            {
                OnPropertyChanged(nameof(CanFetchProviderModels));
            }
        }
    }

    public bool CanFetchProviderModels => !IsFetchingProviderModels;

    private string _providerModelFetchStatus = string.Empty;
    public string ProviderModelFetchStatus
    {
        get => _providerModelFetchStatus;
        private set
        {
            if (SetProperty(ref _providerModelFetchStatus, value))
            {
                OnPropertyChanged(nameof(HasProviderModelFetchStatus));
            }
        }
    }

    public bool HasProviderModelFetchStatus => ProviderModelFetchStatus.Length > 0;

    public async Task FetchProviderModelsAsync()
    {
        if (_detailProvider is null || IsFetchingProviderModels)
        {
            return;
        }

        IsFetchingProviderModels = true;
        ProviderModelFetchStatus = Loc.T("正在从 /models 获取模型…");
        try
        {
            var result = await _core.FetchProviderModelsAsync(
                _detailProvider.Id,
                CancellationToken.None).ConfigureAwait(true);
            var models = new List<string>();
            if (result.ValueKind == JsonValueKind.Object
                && result.TryGetProperty("models", out var values)
                && values.ValueKind == JsonValueKind.Array)
            {
                foreach (var value in values.EnumerateArray())
                {
                    if (value.ValueKind == JsonValueKind.String
                        && value.GetString() is { Length: > 0 } model
                        && !models.Contains(model, StringComparer.OrdinalIgnoreCase))
                    {
                        models.Add(model);
                    }
                }
            }

            ProviderFetchedModels.Clear();
            foreach (var model in models)
            {
                ProviderFetchedModels.Add(model);
            }
            OnPropertyChanged(nameof(HasProviderFetchedModels));

            if (models.Count == 0)
            {
                ProviderModelFetchStatus = Loc.T("提供商没有返回模型。");
                return;
            }

            if (result.TryGetProperty("protocol", out var protocol)
                && protocol.ValueKind == JsonValueKind.String
                && _editingProviderModel is null)
            {
                ProviderModelProtocolIndex = protocol.GetString() switch
                {
                    "anthropic" => 1,
                    "openai-responses" => 2,
                    _ => 0
                };
                if (result.TryGetProperty("url", out var url)
                    && url.ValueKind == JsonValueKind.String)
                {
                    ProviderModelDraftUrl = url.GetString() ?? string.Empty;
                }
            }

            SelectedProviderFetchedModel = ProviderFetchedModels[0];
            ProviderModelFetchStatus =
                Loc.F("已获取 {0} 个模型；选择后自动填入模型 ID。", (models.Count));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            ProviderModelFetchStatus = Loc.F("获取模型列表失败：{0}", (error.Message));
        }
        finally
        {
            IsFetchingProviderModels = false;
        }
    }

    private void ClearProviderFetchedModels()
    {
        ProviderFetchedModels.Clear();
        _selectedProviderFetchedModel = string.Empty;
        OnPropertyChanged(nameof(SelectedProviderFetchedModel));
        OnPropertyChanged(nameof(HasProviderFetchedModels));
        ProviderModelFetchStatus = string.Empty;
    }

    private void ResetProviderModelReasoningLevels(
        IEnumerable<string> enabledLevels,
        string defaultLevel)
    {
        var enabled = new HashSet<string>(enabledLevels, StringComparer.OrdinalIgnoreCase);
        ProviderModelReasoningLevels.Clear();
        foreach (var level in ReasoningLevels)
        {
            ProviderModelReasoningLevels.Add(new ReasoningLevelChoice(
                level,
                level,
                enabled.Contains(level),
                RefreshProviderModelReasoningChoices));
        }

        ProviderModelDefaultReasoningChoices.Clear();
        foreach (var level in ReasoningLevels.Where(enabled.Contains))
        {
            ProviderModelDefaultReasoningChoices.Add(level);
        }

        SelectedProviderModelDefaultReasoning = ResolveReasoningDefault(defaultLevel);
    }

    private void RefreshProviderModelReasoningChoices()
    {
        var current = SelectedProviderModelDefaultReasoning;
        var enabled = ProviderModelReasoningLevels
            .Where(level => level.IsEnabled)
            .Select(level => level.Value)
            .ToList();

        // Avoid Clear(): clearing the bound collection also clears the ComboBox
        // selection. Adding a level must leave the current default untouched.
        for (var index = ProviderModelDefaultReasoningChoices.Count - 1; index >= 0; index--)
        {
            if (!enabled.Contains(
                    ProviderModelDefaultReasoningChoices[index],
                    StringComparer.OrdinalIgnoreCase))
            {
                ProviderModelDefaultReasoningChoices.RemoveAt(index);
            }
        }

        for (var index = 0; index < enabled.Count; index++)
        {
            var existing = IndexOfReasoningChoice(enabled[index]);
            if (existing == index)
            {
                continue;
            }

            if (existing >= 0)
            {
                ProviderModelDefaultReasoningChoices.Move(existing, index);
            }
            else
            {
                ProviderModelDefaultReasoningChoices.Insert(index, enabled[index]);
            }
        }

        if (enabled.Contains(current, StringComparer.OrdinalIgnoreCase))
        {
            return;
        }

        SelectedProviderModelDefaultReasoning = NextReasoningDefault(current, enabled);
    }

    private string ResolveReasoningDefault(string current)
    {
        if (ProviderModelDefaultReasoningChoices.Contains(
                current,
                StringComparer.OrdinalIgnoreCase))
        {
            return current;
        }

        if (ProviderModelDefaultReasoningChoices.Contains("medium", StringComparer.OrdinalIgnoreCase))
        {
            return "medium";
        }

        return ProviderModelDefaultReasoningChoices.FirstOrDefault() ?? string.Empty;
    }

    private int IndexOfReasoningChoice(string level)
    {
        for (var index = 0; index < ProviderModelDefaultReasoningChoices.Count; index++)
        {
            if (string.Equals(
                    ProviderModelDefaultReasoningChoices[index],
                    level,
                    StringComparison.OrdinalIgnoreCase))
            {
                return index;
            }
        }

        return -1;
    }

    private static string NextReasoningDefault(
        string current,
        IReadOnlyList<string> enabled)
    {
        if (enabled.Count == 0)
        {
            return string.Empty;
        }

        var index = Array.FindIndex(
            ReasoningLevels,
            level => string.Equals(level, current, StringComparison.OrdinalIgnoreCase));
        if (index >= 0)
        {
            for (var next = index + 1; next < ReasoningLevels.Length; next++)
            {
                if (enabled.Contains(ReasoningLevels[next], StringComparer.OrdinalIgnoreCase))
                {
                    return ReasoningLevels[next];
                }
            }
        }

        if (string.IsNullOrWhiteSpace(current)
            && enabled.Contains("medium", StringComparer.OrdinalIgnoreCase))
        {
            return "medium";
        }

        return enabled[^1];
    }

    public void OpenAddProviderModel()
    {
        _editingProviderModel = null;
        ProviderModelDraftName = string.Empty;
        ProviderModelDraftId = string.Empty;
        ProviderModelDraftUrl = string.Empty;
        ProviderModelDraftContextWindow = "128000";
        ProviderModelDraftCompactThreshold = "0.8";
        ProviderModelDraftMaxOutput = "8192";
        ProviderModelProtocolIndex = 0;
        ProviderModelDraftUrl = ProviderProtocolUrl(0);
        ResetProviderModelReasoningLevels(DefaultReasoningLevels, "medium");
        ProviderModelFormStatus = string.Empty;
        ClearProviderFetchedModels();
        OnPropertyChanged(nameof(ProviderModelFormTitle));
        IsProviderModelFormOpen = true;
    }

    public void OpenEditProviderModel(ProviderModelRow model)
    {
        _editingProviderModel = model;
        ProviderModelDraftName = model.Name;
        ProviderModelDraftId = model.Id;
        ProviderModelDraftUrl = model.Url;
        ProviderModelDraftContextWindow = model.ContextWindow.ToString(CultureInfo.InvariantCulture);
        ProviderModelDraftCompactThreshold =
            model.CompactThreshold.ToString("0.##", CultureInfo.InvariantCulture);
        ProviderModelDraftMaxOutput = model.MaxOutputTokens.ToString(CultureInfo.InvariantCulture);
        var protocolIndex = model.Protocol switch
        {
            "anthropic" => 1,
            "openai-responses" => 2,
            _ => 0
        };
        var providerUrl = ProviderProtocolUrl(protocolIndex);
        var modelUrl = model.Url.Trim();
        var custom = modelUrl.Length > 0
            && providerUrl.Length > 0
            && !string.Equals(modelUrl, providerUrl, StringComparison.OrdinalIgnoreCase);
        _providerModelCustomProtocolIndex = protocolIndex;
        ProviderModelProtocolIndex = custom ? 3 : protocolIndex;
        ProviderModelDraftUrl = custom || modelUrl.Length > 0 ? modelUrl : providerUrl;
        var supportedLevels = model.ReasoningEfforts.Count > 0
            ? model.ReasoningEfforts
            : DefaultReasoningLevels;
        ResetProviderModelReasoningLevels(supportedLevels, model.ReasoningEffort);
        ProviderModelFormStatus = string.Empty;
        ClearProviderFetchedModels();
        OnPropertyChanged(nameof(ProviderModelFormTitle));
        IsProviderModelFormOpen = true;
    }

    public void CloseProviderModelForm()
    {
        IsProviderModelFormOpen = false;
        _editingProviderModel = null;
        ProviderModelFormStatus = string.Empty;
        ClearProviderFetchedModels();
    }

    public async Task SaveProviderModelAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        var id = ProviderModelDraftId.Trim();
        if (id.Length == 0)
        {
            ProviderModelFormStatus = Loc.T("请填写模型 ID。");
            return;
        }

        var url = ProviderModelDraftUrl.Trim();
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
        {
            ProviderModelFormStatus = Loc.T("模型 URL 必须是完整的 http:// 或 https:// 地址。");
            return;
        }

        if (!int.TryParse(
                ProviderModelDraftContextWindow.Trim(),
                NumberStyles.Integer,
                CultureInfo.InvariantCulture,
                out var contextWindow)
            || contextWindow <= 0)
        {
            ProviderModelFormStatus = Loc.T("上下文窗口必须是正整数。");
            return;
        }

        if (!double.TryParse(
                ProviderModelDraftCompactThreshold.Trim(),
                NumberStyles.Float,
                CultureInfo.InvariantCulture,
                out var compactThreshold)
            || compactThreshold <= 0
            || compactThreshold > 1)
        {
            ProviderModelFormStatus = Loc.T("压缩阈值必须在 0 到 1 之间。");
            return;
        }

        if (!int.TryParse(
                ProviderModelDraftMaxOutput.Trim(),
                NumberStyles.Integer,
                CultureInfo.InvariantCulture,
                out var maxOutput)
            || maxOutput <= 0)
        {
            ProviderModelFormStatus = Loc.T("最大输出 tokens 必须是正整数。");
            return;
        }

        var duplicate = ProviderModels.Any(model =>
            !ReferenceEquals(model, _editingProviderModel)
            && string.Equals(model.Id, id, StringComparison.OrdinalIgnoreCase));
        if (duplicate)
        {
            ProviderModelFormStatus = Loc.T("这个提供商下已经有同名模型。");
            return;
        }

        var protocolIndex = ProviderModelProtocolIndex == 3
            ? _providerModelCustomProtocolIndex
            : ProviderModelProtocolIndex;
        var supportedLevels = ProviderModelReasoningLevels
            .Where(level => level.IsEnabled)
            .Select(level => level.Value)
            .ToList();
        if (supportedLevels.Count == 0)
        {
            ProviderModelFormStatus = Loc.T("请至少启用一个思考等级。");
            return;
        }

        var defaultReasoning = ProviderModelDefaultReasoningChoices.Contains(
                SelectedProviderModelDefaultReasoning,
                StringComparer.OrdinalIgnoreCase)
            ? SelectedProviderModelDefaultReasoning
            : supportedLevels[0];
        var provider = _detailProvider;
        var previous = _editingProviderModel;
        var previousIndex = previous is null ? -1 : ProviderModels.IndexOf(previous);
        var row = new ProviderModelRow(
            id,
            ProviderProtocol(protocolIndex),
            url,
            contextWindow,
            compactThreshold,
            maxOutput,
            previous?.Enabled ?? true,
            defaultReasoning,
            supportedLevels,
            ProviderModelDraftName.Trim());
        if (previousIndex >= 0)
        {
            ProviderModels[previousIndex] = row;
        }
        else
        {
            ProviderModels.Add(row);
        }

        NotifyProviderModelsChanged();
        CloseProviderModelForm();
        if (!await SaveProviderModelsAsync().ConfigureAwait(true)
            && ReferenceEquals(_detailProvider, provider))
        {
            var rowIndex = ProviderModels.IndexOf(row);
            if (rowIndex >= 0)
            {
                if (previous is null)
                {
                    ProviderModels.RemoveAt(rowIndex);
                }
                else
                {
                    ProviderModels[rowIndex] = previous;
                }
            }

            NotifyProviderModelsChanged();
        }
    }

    public async Task DeleteProviderModelAsync(ProviderModelRow model)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        var index = ProviderModels.IndexOf(model);
        if (index < 0)
        {
            return;
        }

        ProviderModels.RemoveAt(index);
        NotifyProviderModelsChanged();
        if (!await SaveProviderModelsAsync().ConfigureAwait(true))
        {
            ProviderModels.Insert(index, model);
            NotifyProviderModelsChanged();
        }
    }

    public async Task SetProviderModelEnabledAsync(ProviderModelRow model, bool enabled)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        model.Enabled = enabled;
        if (!await SaveProviderModelsAsync().ConfigureAwait(true))
        {
            model.Enabled = !enabled;
        }
    }

    private async Task<bool> SaveProviderModelsAsync()
    {
        var provider = _detailProvider;
        if (provider is null)
        {
            ProviderDetailStatus = Loc.T("请先打开一个提供商。");
            return false;
        }

        var models = ProviderModels.ToList();
        // Model edits must not remove protocols saved from the connection form.
        var protocols = provider.Protocols
            .ToDictionary(
                pair => pair.Key,
                pair => (string?)pair.Value,
                StringComparer.OrdinalIgnoreCase);
        void AddEnabled(string key, string url, bool enabled)
        {
            if (enabled && !string.IsNullOrWhiteSpace(url))
            {
                protocols[key] = url.Trim();
            }
        }

        AddEnabled("openai-chat", ProviderDraftChatUrl, ProviderChatProtocolEnabled);
        AddEnabled("anthropic", ProviderDraftAnthropicUrl, ProviderAnthropicProtocolEnabled);
        AddEnabled("openai-responses", ProviderDraftResponsesUrl, ProviderResponsesProtocolEnabled);
        foreach (var model in models)
        {
            if (!string.IsNullOrWhiteSpace(model.Url)
                && !protocols.ContainsKey(model.Protocol))
            {
                protocols[model.Protocol] = model.Url;
            }
        }
        var parameters = new Dictionary<string, object?>
        {
            ["id"] = provider.Id,
            ["enabled"] = provider.Enabled,
            ["protocols"] = protocols,
            ["models"] = models.Select(model => new Dictionary<string, object?>
            {
                ["id"] = model.Id,
                ["name"] = model.Name,
                ["protocol"] = model.Protocol,
                ["context_window"] = model.ContextWindow,
                ["compact_threshold"] = model.CompactThreshold,
                ["max_output_tokens"] = model.MaxOutputTokens,
                ["url"] = model.Url,
                ["enabled"] = model.Enabled,
                ["reasoning_effort"] = model.ReasoningEffort,
                ["reasoning_efforts"] = model.ReasoningEfforts
            }).ToArray()
        };

        try
        {
            await _core.UpsertProviderAsync(parameters, CancellationToken.None).ConfigureAwait(true);
            provider.SetProtocols(SavedProtocols(protocols));
            provider.SetModels(models
                .Select(model => new CoreModelOption(
                    provider.Id,
                    model.Id,
                    model.Enabled,
                    provider.KeyConfigured)
                {
                    Protocol = model.Protocol,
                    Url = model.Url,
                    ContextWindow = model.ContextWindow,
                    CompactThreshold = model.CompactThreshold,
                    MaxOutputTokens = model.MaxOutputTokens,
                    Name = model.Name,
                    ReasoningEffort = model.ReasoningEffort,
                    ReasoningEfforts = model.ReasoningEfforts
                })
                .ToList());
            SaveProviderCache();
            return true;
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            if (ReferenceEquals(_detailProvider, provider))
            {
                ProviderDetailStatus = Loc.F("保存模型配置失败：{0}", (error.Message));
            }

            return false;
        }
    }

    private string _providerDetailApiKey = string.Empty;
    public string ProviderDetailApiKey
    {
        get => _providerDetailApiKey;
        set => SetProperty(ref _providerDetailApiKey, value);
    }

    public async Task SaveProviderDetailApiKeyAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        var provider = _detailProvider;
        if (provider is null)
        {
            return;
        }

        var key = ProviderDetailApiKey.Trim();
        if (key.Length == 0)
        {
            ProviderDetailStatus = Loc.T("请先输入 API Key。");
            return;
        }

        try
        {
            await _core.SetProviderApiKeyAsync(provider.Id, key, CancellationToken.None)
                .ConfigureAwait(true);
            provider.SetKeyConfigured(true);
            if (ReferenceEquals(_detailProvider, provider))
            {
                ProviderDetailApiKey = string.Empty;
                OnPropertyChanged(nameof(ProviderDetailKeyStatus));
            }
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            if (ReferenceEquals(_detailProvider, provider))
            {
                ProviderDetailStatus = Loc.F("保存 API Key 失败：{0}", (error.Message));
            }
        }
    }

    private static string NormalizeModelProtocol(string protocol) => protocol.ToLowerInvariant() switch
    {
        "anthropic" => "anthropic",
        "openai-responses" => "openai-responses",
        _ => "openai-chat"
    };

    private readonly HashSet<string> _providerTogglesInFlight = new(StringComparer.OrdinalIgnoreCase);
    private static readonly TimeSpan ProviderRefreshCache = TimeSpan.FromMinutes(5);
    private DateTimeOffset _providersRefreshedAt;
    private bool _providersRefreshing;
    private bool _providerSaveInFlight;

    /// <summary>Persists a provider's enabled flag through Core.</summary>
    public async Task SetProviderEnabledAsync(ProviderCardRow provider, bool enabled)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (!_providerTogglesInFlight.Add(provider.Id))
        {
            return;
        }

        try
        {
            await _core.SetProviderEnabledAsync(provider.Id, enabled, CancellationToken.None)
                .ConfigureAwait(true);
            provider.Enabled = enabled;
            ProviderStatusText =
                Loc.F("已{0} {1}；重新连接 KL Core 后应用到聊天。", (enabled ? Loc.T("启用") : Loc.T("停用")), (provider.Name));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            provider.Enabled = !enabled;
            ProviderStatusText = Loc.F("无法更新 {0}：{1}", (provider.Name), (error.Message));
        }
        finally
        {
            _providerTogglesInFlight.Remove(provider.Id);
        }
    }

    public void OpenProviderForm()
    {
        ProviderFormStatus = string.Empty;
        ProviderStatusText = string.Empty;
        CloseProviderDetail();
        ProviderDraftName = string.Empty;
        ProviderDraftNote = string.Empty;
        ProviderDraftWebsite = string.Empty;
        ProviderDraftChatUrl = string.Empty;
        ProviderDraftAnthropicUrl = string.Empty;
        ProviderDraftResponsesUrl = string.Empty;
        ProviderChatSuffixIndex = 1;
        ProviderAnthropicSuffixIndex = 1;
        ProviderResponsesSuffixIndex = 1;
        ProviderDraftApiKey = string.Empty;
        ProviderChatProtocolEnabled = true;
        ProviderAnthropicProtocolEnabled = false;
        ProviderResponsesProtocolEnabled = false;
        IsProviderFormOpen = true;
    }

    public void CloseProviderForm()
    {
        IsProviderFormOpen = false;
        ProviderDraftApiKey = string.Empty;
        ProviderFormStatus = string.Empty;
    }

    /// <summary>Re-reads Core's provider catalog and config over one Core connection.</summary>
    public async Task RefreshProvidersAsync(bool force = false, bool announce = true)
    {
        if (_providersRefreshing
            || (!force && DateTimeOffset.Now - _providersRefreshedAt < ProviderRefreshCache))
        {
            return;
        }

        _providersRefreshing = true;

        try
        {
            var catalog = await _core.LoadProviderCatalogAsync(CancellationToken.None)
                .ConfigureAwait(true);
            var snapshot = catalog.Snapshot;
            if (!snapshot.Success)
            {
                ProviderStatusText = Loc.F("无法读取提供商：{0}", (snapshot.Error));
                return;
            }

            if (!catalog.ProviderListRead)
            {
                ProviderStatusText = Loc.T("无法刷新提供商：读取 provider.list 失败。");
                return;
            }

            ApplyProviderCards(
                snapshot.ModelOptions,
                snapshot.Models,
                snapshot.Provider,
                snapshot.Provider,
                snapshot.KeyConfigured,
                snapshot.ProviderProtocols);
            MergeConfiguredProviders(catalog.Config);
            EnsureUniqueProviderNames();
            NotifyProviderCardsChanged();
            _providersRefreshedAt = DateTimeOffset.Now;
            if (catalog.ConfigRead)
            {
                SaveProviderCache();
            }
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            ProviderStatusText = Loc.F("无法刷新提供商：{0}", (error.Message));
        }
        finally
        {
            _providersRefreshing = false;
        }
    }

    /// <summary>Writes a provider (and optional key) into Core config.</summary>
    public async Task SaveProviderAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (_providerSaveInFlight)
        {
            return;
        }

        _providerSaveInFlight = true;
        try
        {
            await SaveProviderCoreAsync().ConfigureAwait(true);
        }
        finally
        {
            _providerSaveInFlight = false;
        }
    }

    private async Task SaveProviderCoreAsync()
    {
        var name = ProviderDraftName.Trim();
        if (name.Length == 0)
        {
            ProviderFormStatus = Loc.T("请填写提供商名称。");
            return;
        }

        var website = ProviderDraftWebsite.Trim();
        if (website.Length > 0
            && (!Uri.TryCreate(website, UriKind.Absolute, out var websiteUri)
                || (websiteUri.Scheme != Uri.UriSchemeHttp
                    && websiteUri.Scheme != Uri.UriSchemeHttps)))
        {
            ProviderFormStatus = Loc.T("官网链接必须是完整的 http:// 或 https:// 地址。");
            return;
        }

        var baseUrl = ProviderDraftChatUrl.Trim();
        if (baseUrl.Length == 0)
        {
            ProviderFormStatus = Loc.T("请填写请求地址。");
            return;
        }

        if (!Uri.TryCreate(baseUrl, UriKind.Absolute, out var baseUri)
            || (baseUri.Scheme != Uri.UriSchemeHttp && baseUri.Scheme != Uri.UriSchemeHttps))
        {
            ProviderFormStatus = Loc.T("请求地址必须是完整的 http:// 或 https:// 地址。");
            return;
        }

        // 添加表单把共享的 chat URL 属性当作基础地址，一次生成三种协议。
        var suffixIndex = ProviderChatSuffixIndex;
        var protocols = new Dictionary<string, string?>
        {
            ["openai-chat"] = AppendEndpointSuffix(
                baseUrl, suffixIndex, "/chat/completions", "/v1/chat/completions"),
            ["anthropic"] = AppendEndpointSuffix(
                baseUrl, suffixIndex, "/messages", "/v1/messages"),
            ["openai-responses"] = AppendEndpointSuffix(
                baseUrl, suffixIndex, "/responses", "/v1/responses")
        };

        var id = ProviderIdFromName(name);
        if (ProviderCards.Any(row => string.Equals(row.Id, id, StringComparison.OrdinalIgnoreCase)))
        {
            ProviderFormStatus = Loc.T("这个提供商已存在，请从列表中编辑它。");
            return;
        }

        var parameters = new Dictionary<string, object?>
        {
            ["id"] = id,
            ["enabled"] = true,
            ["protocols"] = protocols,
            ["models"] = Array.Empty<object>()
        };

        var note = ProviderDraftNote.Trim();
        var key = ProviderDraftApiKey.Trim();
        var protocolMap = protocols
            .Where(pair => !string.IsNullOrWhiteSpace(pair.Value))
            .ToDictionary(
                pair => pair.Key,
                pair => pair.Value!,
                StringComparer.OrdinalIgnoreCase);

        // Show the card immediately; the Core write runs after the form closes.
        var inserted = false;
        var card = ProviderCards.FirstOrDefault(existing =>
            string.Equals(existing.Id, id, StringComparison.OrdinalIgnoreCase));
        if (card is null)
        {
            card = new ProviderCardRow(
                id,
                name,
                note,
                website,
                isDefault: false,
                enabled: true,
                keyConfigured: key.Length > 0,
                models: [],
                protocolMap);
            ProviderCards.Insert(0, card);
            inserted = true;
        }

        EnsureUniqueProviderNames();
        NotifyProviderCardsChanged();
        IsProviderFormOpen = false;
        ProviderStatusText = Loc.F("正在写入 {0}…", (name));

        try
        {
            await _core.UpsertProviderWithKeyAsync(
                    parameters,
                    id,
                    key.Length > 0 ? key : null,
                    CancellationToken.None)
                .ConfigureAwait(true);

            var profiles = _state.ProviderProfiles ??= [];
            profiles[id] = new ProviderProfileState
            {
                DisplayName = name,
                Note = note,
                Website = website
            };
            SaveState();

            card.Name = name;
            card.Note = note;
            card.Website = website;
            card.SetKeyConfigured(key.Length > 0);
            card.SetProtocols(protocolMap);
            EnsureUniqueProviderNames();
            SaveProviderCache();

            ProviderDraftApiKey = string.Empty;
            ProviderFormStatus = string.Empty;
            ProviderStatusText = Loc.F("已写入 {0}；可在提供商详情中继续添加模型。", (id));
            _ = RefreshProvidersAsync(force: true, announce: false);
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            if (inserted)
            {
                ProviderCards.Remove(card);
                NotifyProviderCardsChanged();
            }

            IsProviderFormOpen = true;
            ProviderStatusText = string.Empty;
            ProviderFormStatus = Loc.F("保存提供商失败：{0}", (error.Message));
        }
    }

    private static IReadOnlyDictionary<string, string> SavedProtocols(
        IReadOnlyDictionary<string, string?> protocols) =>
        protocols
            .Where(pair => !string.IsNullOrWhiteSpace(pair.Value))
            .ToDictionary(
                pair => pair.Key,
                pair => pair.Value!,
                StringComparer.OrdinalIgnoreCase);

    private string ProviderChatEndpoint() =>
        AppendEndpointSuffix(
            ProviderDraftChatUrl, ProviderChatSuffixIndex, "/chat/completions", "/v1/chat/completions");

    private string ProviderAnthropicEndpoint() =>
        AppendEndpointSuffix(
            ProviderDraftAnthropicUrl, ProviderAnthropicSuffixIndex, "/messages", "/v1/messages");

    private string ProviderResponsesEndpoint() =>
        AppendEndpointSuffix(
            ProviderDraftResponsesUrl, ProviderResponsesSuffixIndex, "/responses", "/v1/responses");

    private static string AppendEndpointSuffix(
        string url,
        int suffixIndex,
        string shortSuffix,
        string versionedSuffix)
    {
        url = url.Trim().TrimEnd('/');
        if (url.Length == 0)
        {
            return string.Empty;
        }

        var suffix = suffixIndex switch
        {
            1 => shortSuffix,
            2 => versionedSuffix,
            _ => string.Empty
        };
        return suffix.Length > 0 && !url.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)
            ? url + suffix
            : url;
    }

    private static string ProviderIdFromName(string name)
    {
        var id = NormalizeProviderId(name);
        if (id.Length > 0)
        {
            return id;
        }

        // Non-ASCII names normalize to nothing; derive a stable id so the
        // same name cannot be added twice with different ids.
        var hash = System.Security.Cryptography.SHA256.HashData(
            System.Text.Encoding.UTF8.GetBytes(name.Trim()));
        return $"provider-{Convert.ToHexString(hash)[..12].ToLowerInvariant()}";
    }

    private static string NormalizeProviderId(string value)
    {
        var normalized = string.Concat(value
            .Trim()
            .ToLowerInvariant()
            .Select(character => char.IsAsciiLetterOrDigit(character)
                || character is '-' or '_' or '.'
                    ? character
                    : '-'))
            .Trim('-', '_', '.');
        return normalized;
    }

    private string ProviderProtocolUrl(int index) => index switch
    {
        1 => ProviderDraftAnthropicUrl.Trim(),
        2 => ProviderDraftResponsesUrl.Trim(),
        _ => ProviderDraftChatUrl.Trim()
    };

    private static string ProviderProtocol(int index) => index switch
    {
        1 => "anthropic",
        2 => "openai-responses",
        _ => "openai-chat"
    };

    private static (int ContextWindow, int MaxOutputTokens) ProviderLimits(string protocol) =>
        protocol switch
        {
            "anthropic" => (200_000, 8_192),
            "openai-responses" => (256_000, 16_384),
            _ => (128_000, 8_192)
        };

    /// <summary>Groups the Core provider catalog into the Usage → provider card.</summary>
    private void ApplyProviderCards(
        IReadOnlyList<CoreModelOption> options,
        IReadOnlyList<string> models,
        string provider,
        string activeProvider,
        bool keyConfigured,
        IReadOnlyList<CoreProviderProtocols> protocols)
    {
        if (options.Count == 0 && provider.Length > 0)
        {
            options = models
                .Select(model => new CoreModelOption(provider, model, true, keyConfigured))
                .ToList();
        }

        var profiles = _state.ProviderProfiles ??= [];
        var rows = options
            .Where(option => !string.IsNullOrWhiteSpace(option.Provider))
            .GroupBy(option => option.Provider, StringComparer.OrdinalIgnoreCase)
            .Select(group =>
            {
                var id = group.Key;
                profiles.TryGetValue(id.ToLowerInvariant(), out var profile);
                var protocolUrls = protocols
                    .FirstOrDefault(entry =>
                        string.Equals(entry.Provider, id, StringComparison.OrdinalIgnoreCase))
                    ?.AsMap();
                return new ProviderCardRow(
                    id,
                    ProviderText(profile?.DisplayName, ProviderDisplayName(id)),
                    ProviderText(profile?.Note, Loc.T("已接入的模型提供商")),
                    ProviderText(profile?.Website, string.Empty),
                    string.Equals(id, activeProvider, StringComparison.OrdinalIgnoreCase),
                    true,
                    group.Any(option => option.KeyConfigured),
                    group.ToList(),
                    protocolUrls);
            })
            .ToList();

        // A provider can exist with no models yet; keep it visible from its protocol URLs.
        foreach (var entry in protocols)
        {
            if (string.IsNullOrWhiteSpace(entry.Provider)
                || rows.Any(row => string.Equals(row.Id, entry.Provider, StringComparison.OrdinalIgnoreCase)))
            {
                continue;
            }

            profiles.TryGetValue(entry.Provider.ToLowerInvariant(), out var profile);
            rows.Add(new ProviderCardRow(
                entry.Provider,
                ProviderText(profile?.DisplayName, ProviderDisplayName(entry.Provider)),
                ProviderText(profile?.Note, Loc.T("已接入的模型提供商")),
                ProviderText(profile?.Website, string.Empty),
                isDefault: false,
                enabled: true,
                keyConfigured: false,
                models: [],
                entry.AsMap()));
        }

        ApplyProviderRows(rows
            .OrderByDescending(row => row.IsDefault)
            .ThenByDescending(row => row.Enabled)
            .ThenBy(row => row.Name, StringComparer.CurrentCultureIgnoreCase)
            .ToList());
        RefreshComposerReasoningEfforts();
    }

    /// <summary>Applies provider rows in place so the ten-second refresh does not flicker.</summary>
    private void ApplyProviderRows(IReadOnlyList<ProviderCardRow> rows)
    {
        foreach (var row in rows)
        {
            var current = ProviderCards.FirstOrDefault(candidate =>
                string.Equals(candidate.Id, row.Id, StringComparison.OrdinalIgnoreCase));
            if (current is null)
            {
                ProviderCards.Add(row);
                continue;
            }

            current.Name = row.Name;
            current.Note = row.Note;
            current.Website = row.Website;
            current.Enabled = row.Enabled;
            current.SetKeyConfigured(row.KeyConfigured);
            current.SetModels(row.Models);
            current.SetProtocols(row.Protocols);
        }

        foreach (var stale in ProviderCards
            .Where(card => !rows.Any(row =>
                string.Equals(row.Id, card.Id, StringComparison.OrdinalIgnoreCase)))
            .ToList())
        {
            ProviderCards.Remove(stale);
        }

        RemoveDuplicateProviderCards();
        EnsureUniqueProviderNames();
        NotifyProviderCardsChanged();
    }

    private void RemoveDuplicateProviderCards()
    {
        foreach (var duplicate in ProviderCards
            .GroupBy(card => card.Id, StringComparer.OrdinalIgnoreCase)
            .Where(group => group.Count() > 1)
            .SelectMany(group => group.Skip(1))
            .ToList())
        {
            ProviderCards.Remove(duplicate);
        }
    }

    private void EnsureUniqueProviderNames()
    {
        var used = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var card in ProviderCards
            .OrderByDescending(card => card.IsDefault)
            .ThenByDescending(card => card.Enabled)
            .ThenBy(card => card.Name, StringComparer.CurrentCultureIgnoreCase)
            .ThenBy(card => card.Id, StringComparer.OrdinalIgnoreCase)
            .ToList())
        {
            var baseName = string.IsNullOrWhiteSpace(card.Name) ? card.Id : card.Name.Trim();
            if (used.Add(baseName))
            {
                card.Name = baseName;
                continue;
            }

            var suffix = " copy";
            var candidate = baseName + suffix;
            while (!used.Add(candidate))
            {
                suffix += "copy";
                candidate = baseName + suffix;
            }

            card.Name = candidate;
        }
    }

    private void NotifyProviderCardsChanged()
    {
        OnPropertyChanged(nameof(HasProviderCards));
        OnPropertyChanged(nameof(ShowNoProviderCards));
        OnPropertyChanged(nameof(ProviderSummaryText));
    }

    private void HydrateProviderCache()
    {
        var cached = _providerCacheStore.Load();
        if (cached is null || cached.Providers.Count == 0)
        {
            return;
        }

        var profiles = _state.ProviderProfiles ??= [];
        var rows = new List<ProviderCardRow>();
        foreach (var entry in cached.Providers)
        {
            if (entry is null)
            {
                continue;
            }

            var id = entry.Id?.Trim() ?? string.Empty;
            if (id.Length == 0)
            {
                continue;
            }

            profiles.TryGetValue(id.ToLowerInvariant(), out var profile);
            rows.Add(new ProviderCardRow(
                id,
                string.IsNullOrWhiteSpace(profile?.DisplayName)
                    ? entry.Name ?? string.Empty
                    : profile.DisplayName.Trim(),
                profile is null ? entry.Note ?? string.Empty : profile.Note,
                profile is null ? entry.Website ?? string.Empty : profile.Website,
                entry.IsDefault,
                entry.Enabled,
                entry.KeyConfigured,
                entry.Models ?? [],
                entry.Protocols));
        }

        if (rows.Count > 0)
        {
            ApplyProviderRows(rows);
        }
    }

    /// <summary>Persists the cards the page shows; the file never contains API keys.</summary>
    private void SaveProviderCache()
    {
        RemoveDuplicateProviderCards();
        EnsureUniqueProviderNames();
        _providerCacheStore.Save(ProviderCards.Select(row => new ProviderCacheEntry
        {
            Id = row.Id,
            Name = row.Name,
            Note = row.Note,
            Website = row.Website,
            IsDefault = row.IsDefault,
            Enabled = row.Enabled,
            KeyConfigured = row.KeyConfigured,
            Models = row.Models.ToList(),
            Protocols = new Dictionary<string, string>(row.Protocols, StringComparer.OrdinalIgnoreCase)
        }).ToList());
    }

    private static string ProviderText(string? value, string fallback) =>
        string.IsNullOrWhiteSpace(value) ? fallback : value.Trim();

    /// <summary>Adds disabled providers that the live router does not list.</summary>
    private void MergeConfiguredProviders(JsonElement configResult)
    {
        if (configResult.ValueKind != JsonValueKind.Object
            || !configResult.TryGetProperty("config", out var config)
            || !config.TryGetProperty("providers", out var providers)
            || providers.ValueKind != JsonValueKind.Object)
        {
            return;
        }

        var profiles = _state.ProviderProfiles ??= [];
        var added = false;
        foreach (var provider in providers.EnumerateObject())
        {
            var id = provider.Name;
            if (id.Length == 0
                || ProviderCards.Any(row => string.Equals(row.Id, id, StringComparison.OrdinalIgnoreCase)))
            {
                continue;
            }

            var enabled = provider.Value.ValueKind == JsonValueKind.Object
                && provider.Value.TryGetProperty("enabled", out var enabledValue)
                && enabledValue.ValueKind == JsonValueKind.True;
            profiles.TryGetValue(id.ToLowerInvariant(), out var profile);
            ProviderCards.Add(new ProviderCardRow(
                id,
                ProviderText(profile?.DisplayName, ProviderDisplayName(id)),
                ProviderText(profile?.Note, Loc.T("已接入的模型提供商")),
                ProviderText(profile?.Website, string.Empty),
                isDefault: false,
                enabled,
                keyConfigured: false,
                models: []));
            added = true;
        }

        if (added)
        {
            NotifyProviderCardsChanged();
        }
    }

    private static string ProviderDisplayName(string id) => id.ToLowerInvariant() switch
    {
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "deepseek" => "DeepSeek",
        "opencode" => "OpenCode",
        "openrouter" => "OpenRouter",
        "google" or "gemini" => "Google Gemini",
        "xai" => "xAI",
        "ollama" => "Ollama",
        "fake" => "Scripted / Fake",
        _ => id
    };
}
