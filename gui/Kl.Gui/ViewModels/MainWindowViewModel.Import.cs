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
    public async Task DiscoverImportsAsync()
    {
        if (IsRemoteCore)
        {
            ImportStatusText = RemoteDisabled(Loc.T("导入扫描"));
            return;
        }
        if (IsImportScanning)
        {
            return;
        }

        IsImportScanning = true;
        ImportStatusText = Loc.T("正在扫描 Codex 和 Claude 的安全配置项…");
        try
        {
            var service = _importService;
            var candidates = await Task.Run(service.Discover).ConfigureAwait(true);
            ImportCandidates.Clear();
            foreach (var candidate in candidates)
            {
                ImportCandidates.Add(new ImportCandidateRow(candidate, NotifyImportSelection));
            }

            ImportStatusText = candidates.Count == 0
                ? Loc.T("没有找到可导入项。")
                : Loc.F("找到 {0} 个可导入项。", (candidates.Count));
        }
        catch (Exception error)
        {
            ImportStatusText = Loc.F("扫描失败：{0}", (error.Message));
        }
        finally
        {
            IsImportScanning = false;
            OnPropertyChanged(nameof(HasImportCandidates));
            OnPropertyChanged(nameof(CanImportSelected));
        }
    }

    public async Task ImportSelectedAsync()
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (IsRemoteCore)
        {
            ImportStatusText = RemoteDisabled(Loc.T("导入"));
            return;
        }
        var selected = ImportCandidates.Where(item => item.IsSelected).ToList();
        if (selected.Count == 0)
        {
            return;
        }

        IsImportScanning = true;
        var imported = 0;
        try
        {
            foreach (var row in selected)
            {
                row.Status = Loc.T("导入中…");
                var service = _importService;
                var candidate = row.Candidate;
                var result = await Task.Run(() => service.Import(candidate)).ConfigureAwait(true);
                row.Status = result.Message;
                if (result.Success)
                {
                    imported++;
                }
            }

            ImportStatusText = Loc.F("已处理 {0} 项，成功 {1} 项。", (selected.Count), (imported));
        }
        catch (Exception error)
        {
            ImportStatusText = Loc.F("导入失败：{0}", (error.Message));
        }
        finally
        {
            IsImportScanning = false;
            OnPropertyChanged(nameof(CanImportSelected));
        }
    }

    public void RefreshSettingsDraft()
    {
        SettingsPermissionMode = _state.PermissionMode;
        SettingsContentFontSize = _state.ContentFontSize;
        SetSettingsStatus(string.Empty, isError: false);
    }

    public string DoctorSummary
    {
        get => _doctorSummary;
        private set
        {
            if (SetProperty(ref _doctorSummary, value))
            {
                OnPropertyChanged(nameof(HasDoctorSummary));
            }
        }
    }

    public bool HasDoctorSummary => _doctorSummary.Length > 0;
    public bool HasDoctorChecks => DoctorChecks.Count > 0;

    public bool IsDoctorRunning
    {
        get => _isDoctorRunning;
        private set
        {
            if (SetProperty(ref _isDoctorRunning, value))
            {
                OnPropertyChanged(nameof(CanRunDoctor));
            }
        }
    }

    public bool CanRunDoctor => !IsDoctorRunning;

    public string LibraryDraftTitle
    {
        get => _libraryDraftTitle;
        set => SetProperty(ref _libraryDraftTitle, value);
    }

    public string LibraryDraftContent
    {
        get => _libraryDraftContent;
        set => SetProperty(ref _libraryDraftContent, value);
    }

    public bool HasLibraryItems => LibraryItems.Count > 0;

    /// <summary>The first four saved prompts, offered as chips on the empty home screen.</summary>
    private void RefreshHomeSuggestions()
    {
        HomeSuggestions.Clear();
        foreach (var item in LibraryItems.Take(4))
        {
            HomeSuggestions.Add(item);
        }
        OnPropertyChanged(nameof(HasHomeSuggestions));
    }

    public string LibraryEmptyText =>
        Loc.T("资料库还没有条目。保存常用提示词或规范，之后可一键插入输入框。");

    /// <summary>Saves the draft as a GUI-local library entry.</summary>
    public void SaveLibraryItem()
    {
        var content = LibraryDraftContent.Trim();
        if (content.Length == 0)
        {
            return;
        }

        var state = new LibraryItemState
        {
            Title = LibraryDraftTitle.Trim(),
            Content = content
        };
        _state.LibraryItems.Insert(0, state);
        LibraryItems.Insert(0, new LibraryItemViewModel(state));
        LibraryDraftTitle = string.Empty;
        LibraryDraftContent = string.Empty;
        OnPropertyChanged(nameof(HasLibraryItems));
        RebuildVisibleLibraryItems();
        RefreshHomeSuggestions();
        SaveState();
    }

    public void DeleteLibraryItem(LibraryItemViewModel item)
    {
        _state.LibraryItems.Remove(item.State);
        LibraryItems.Remove(item);
        OnPropertyChanged(nameof(HasLibraryItems));
        RebuildVisibleLibraryItems();
        RefreshHomeSuggestions();
        SaveState();
    }

    /// <summary>Copies an entry into the composer and goes back to the chat draft.</summary>
    public void InsertLibraryItem(LibraryItemViewModel item)
    {
        Composer = string.IsNullOrWhiteSpace(Composer)
            ? item.Content
            : Composer + "\n" + item.Content;
        Navigate(AppSection.Chat);
    }

    public void BeginCreateAutomation(AutomationTemplate? template = null)
    {
        _automationDialogTarget = null;
        AutomationPrompt = template?.Description ?? string.Empty;
        AutomationName = template?.Title ?? string.Empty;
        AutomationRepeat = "daily";
        AutomationTimeOfDay = "09:00";
        AutomationNotify = "important";
        AutomationRunLocal = true;
        AutomationNewChat = false;
        AutomationModel = string.Empty;
        IsAutomationAdvancedOpen = false;
        AutomationDialogStatus = string.Empty;
        RebuildAutomationModelOptions();
        IsAutomationDialogOpen = true;
        OnPropertyChanged(nameof(AutomationDialogTitle));
        OnPropertyChanged(nameof(AutomationSaveLabel));
        OnPropertyChanged(nameof(CanSaveAutomation));
    }

    public void BeginEditAutomation(AutomationItemViewModel automation)
    {
        _automationDialogTarget = automation;
        AutomationPrompt = automation.Prompt;
        AutomationName = automation.Name;
        AutomationRepeat = RepeatKeyFor(automation.State);
        AutomationTimeOfDay = automation.State.TimeOfDay;
        AutomationNotify = automation.State.Notify;
        AutomationRunLocal = automation.State.RunOnThisComputer;
        AutomationNewChat = automation.State.NewChatEachRun;
        AutomationModel = automation.State.Model;
        IsAutomationAdvancedOpen = false;
        AutomationDialogStatus = string.Empty;
        RebuildAutomationModelOptions();
        IsAutomationDialogOpen = true;
        OnPropertyChanged(nameof(AutomationDialogTitle));
        OnPropertyChanged(nameof(AutomationSaveLabel));
        OnPropertyChanged(nameof(CanSaveAutomation));
    }

    private static string RepeatKeyFor(AutomationState state) => (state.IntervalMinutes, state.WeekdaysOnly) switch
    {
        (1440, false) => "daily",
        (1440, true) => "weekdays",
        (10080, _) => "weekly",
        (60, _) => "hourly",
        (20160, _) => "biweekly",
        (43200, _) => "monthly",
        _ => "custom",
    };

    private static (int Minutes, bool Weekdays)? RepeatScheduleFor(string repeat) => repeat switch
    {
        "daily" => (1440, false),
        "weekdays" => (1440, true),
        "weekly" => (10080, false),
        "hourly" => (60, false),
        "biweekly" => (20160, false),
        "monthly" => (43200, false),
        _ => null,
    };

    public void SaveAutomation()
    {
        var prompt = AutomationPrompt.Trim();
        if (prompt.Length == 0 || !TimeSpan.TryParse(AutomationTimeOfDay.Trim(), out _))
        {
            return;
        }

        var name = AutomationName.Trim();
        if (name.Length == 0)
        {
            name = prompt.Split('\n').FirstOrDefault(line => !string.IsNullOrWhiteSpace(line))?.Trim() ?? string.Empty;
        }
        if (name.Length == 0)
        {
            name = Loc.T("新自动化");
        }
        else if (name.Length > 80)
        {
            name = name[..80];
        }

        if (_automationDialogTarget is null)
        {
            var schedule = RepeatScheduleFor(AutomationRepeat) ?? (1440, false);
            var state = new AutomationState
            {
                Name = name,
                Prompt = prompt,
                IntervalMinutes = schedule.Minutes,
                WeekdaysOnly = schedule.Weekdays,
                TimeOfDay = AutomationTimeOfDay.Trim(),
                Notify = AutomationNotify,
                RunOnThisComputer = AutomationRunLocal,
                NewChatEachRun = AutomationNewChat,
                Model = AutomationModel,
                IsEnabled = true,
                CreatedAt = DateTimeOffset.Now
            };
            state.NextRunAt = ComputeNextRun(state, DateTimeOffset.Now);
            _state.Automations.Add(state);
            var item = new AutomationItemViewModel(state);
            Automations.Insert(0, item);
            CloseAutomationDialogs();
            SaveState();
            NotifyAutomationCollectionChanged();
            SelectAutomation(item);
        }
        else
        {
            var target = _automationDialogTarget.State;
            var schedule = RepeatScheduleFor(AutomationRepeat);
            if (schedule is not null)
            {
                target.IntervalMinutes = schedule.Value.Minutes;
                target.WeekdaysOnly = schedule.Value.Weekdays;
            }

            target.Name = name;
            target.Prompt = prompt;
            target.TimeOfDay = AutomationTimeOfDay.Trim();
            target.Notify = AutomationNotify;
            target.RunOnThisComputer = AutomationRunLocal;
            target.NewChatEachRun = AutomationNewChat;
            target.Model = AutomationModel;
            if (target.IsEnabled)
            {
                target.NextRunAt = ComputeNextRun(target, DateTimeOffset.Now);
            }

            _automationDialogTarget.NotifyStateChanged();
            CloseAutomationDialogs();
            SaveState();
            NotifyAutomationCollectionChanged();
        }
    }

    public void CloseAutomationDialogs()
    {
        IsAutomationDialogOpen = false;
        IsAutomationDeleteDialogOpen = false;
        _automationDialogTarget = null;
        _automationDeleteTarget = null;
        AutomationDialogStatus = string.Empty;
        AutomationDeletePrompt = string.Empty;
    }

    public void ToggleAutomation(AutomationItemViewModel automation)
    {
        if (automation.IsRunning)
        {
            return;
        }
        automation.State.IsEnabled = !automation.State.IsEnabled;
        automation.State.NextRunAt = automation.State.IsEnabled
            ? DateTimeOffset.Now.AddMinutes(automation.IntervalMinutes)
            : null;
        automation.NotifyStateChanged();
        SaveState();
        NotifyAutomationCollectionChanged();
    }

    public void BeginDeleteAutomation(AutomationItemViewModel automation)
    {
        _automationDeleteTarget = automation;
        AutomationDeletePrompt = Loc.F("删除自动化“{0}”？历史运行结果也会一起删除。", (automation.Name));
        IsAutomationDeleteDialogOpen = true;
    }

    public void ConfirmDeleteAutomation()
    {
        if (_automationDeleteTarget is null)
        {
            return;
        }
        _state.Automations.Remove(_automationDeleteTarget.State);
        Automations.Remove(_automationDeleteTarget);
        CloseAutomationDialogs();
        SaveState();
        NotifyAutomationCollectionChanged();
    }

    public string ImportCodexHome => _importService.CodexHome;
    public string ImportClaudeHome => _importService.ClaudeHome;
    public bool IsImportScanning
    {
        get => _isImportScanning;
        private set
        {
            if (SetProperty(ref _isImportScanning, value))
            {
                OnPropertyChanged(nameof(CanImportSelected));
            }
        }
    }

    public string ImportStatusText
    {
        get => _importStatusText;
        private set => SetProperty(ref _importStatusText, value);
    }

    public bool HasImportCandidates => ImportCandidates.Count > 0;
    public bool CanImportSelected => !IsImportScanning && ImportCandidates.Any(item => item.IsSelected);

    private void NotifyImportSelection() => OnPropertyChanged(nameof(CanImportSelected));

    public bool ImportPlugin(string sourceDirectory)
    {
        LastImportedPluginPath = null;
        if (IsRemoteCore)
        {
            ErrorMessage = RemoteDisabled(Loc.T("插件导入"));
            return false;
        }
        try
        {
            var source = Path.GetFullPath(sourceDirectory)
                .TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            if (!File.Exists(Path.Combine(source, "plugin.json"))
                && !File.Exists(Path.Combine(source, "manifest.json")))
            {
                ErrorMessage = Loc.T("所选目录中没有 plugin.json 或 manifest.json。");
                return false;
            }

            Directory.CreateDirectory(PluginDirectoryPath);
            var managedRoot = Path.GetFullPath(PluginDirectoryPath)
                .TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar)
                + Path.DirectorySeparatorChar;
            if (source.StartsWith(managedRoot, StringComparison.OrdinalIgnoreCase))
            {
                ErrorMessage = Loc.T("该目录已经位于插件管理目录中。");
                return false;
            }
            var baseName = Path.GetFileName(source);
            if (string.IsNullOrWhiteSpace(baseName))
            {
                baseName = "plugin";
            }
            var target = Path.Combine(PluginDirectoryPath, baseName);
            var suffix = 2;
            while (Directory.Exists(target))
            {
                target = Path.Combine(PluginDirectoryPath, $"{baseName}-{suffix++}");
            }

            var temporary = target + ".tmp-" + Guid.NewGuid().ToString("N");
            KlDataPaths.CopyDirectory(source, temporary);
            Directory.Move(temporary, target);
            LastImportedPluginPath = target;
            RefreshPlugins();
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or ArgumentException)
        {
            ErrorMessage = Loc.F("导入插件失败：{0}", (error.Message));
            return false;
        }
    }

    public string? LastImportedPluginPath { get; private set; }
}
