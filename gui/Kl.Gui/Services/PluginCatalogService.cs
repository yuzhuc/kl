using System.Text.Json;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.Services;

public sealed record LocalPluginInfo(
    string Name,
    string Version,
    string Description,
    string ManifestPath,
    string Author = "",
    string Category = "",
    string Website = "",
    string Capabilities = "",
    bool HasHooks = false);

public interface IPluginCatalogService
{
    string DirectoryPath { get; }
    IReadOnlyList<LocalPluginInfo> Load();
}

public sealed class LocalPluginCatalogService : IPluginCatalogService
{
    public LocalPluginCatalogService(string? directoryPath = null, KlDataPaths? dataPaths = null)
    {
        if (directoryPath is not null)
        {
            DirectoryPath = directoryPath;
            return;
        }

        var paths = dataPaths ?? KlDataPaths.Default;
        paths.EnsureInitialized();
        DirectoryPath = Environment.GetEnvironmentVariable("KL_GUI_PLUGINS")
            ?? paths.PluginsDirectoryPath;
    }

    public string DirectoryPath { get; }

    public IReadOnlyList<LocalPluginInfo> Load()
    {
        Directory.CreateDirectory(DirectoryPath);
        var plugins = new List<LocalPluginInfo>();
        var manifests = Directory.EnumerateFiles(DirectoryPath, "plugin.json", SearchOption.AllDirectories)
            .Concat(Directory.EnumerateFiles(DirectoryPath, "manifest.json", SearchOption.AllDirectories));
        foreach (var manifestPath in manifests)
        {
            try
            {
                using var document = JsonDocument.Parse(File.ReadAllText(manifestPath));
                var root = document.RootElement;
                var fallbackName = new DirectoryInfo(Path.GetDirectoryName(manifestPath)!).Name;
                var name = JsonRead.GetOptionalString(root, "name")?.Trim() ?? JsonRead.GetOptionalString(root, "id")?.Trim() ?? fallbackName;
                var version = JsonRead.GetOptionalString(root, "version")?.Trim() ?? Loc.T("未标注版本");
                var description = JsonRead.GetOptionalString(root, "description")?.Trim() ?? Loc.T("未提供说明");
                var author = JsonRead.GetOptionalString(root, "author")?.Trim() ?? string.Empty;
                var category = JsonRead.GetOptionalString(root, "category")?.Trim() ?? string.Empty;
                var website = JsonRead.GetOptionalString(root, "website")?.Trim()
                    ?? JsonRead.GetOptionalString(root, "homepage")?.Trim() ?? string.Empty;
                var capabilities = JsonRead.GetOptionalString(root, "capabilities")?.Trim() ?? string.Empty;
                var hasHooks = root.TryGetProperty("hooks", out var hooks)
                    && hooks.ValueKind == JsonValueKind.Array && hooks.GetArrayLength() > 0;
                plugins.Add(new LocalPluginInfo(name, version, description, manifestPath,
                    author, category, website, capabilities, hasHooks));
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException)
            {
                // Invalid manifests are ignored so one bad plugin cannot break the catalog.
            }
        }
        return plugins.OrderBy(plugin => plugin.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
    }

}

