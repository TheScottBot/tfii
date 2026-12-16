// Compiled into both test projects, so each drift test finds the repository
// the same way.

using System;
using System.IO;

namespace Tfii.PanelTestSupport;

/// <summary>The repository the tests run in, for the drift tests that read shared files and sources.</summary>
internal static class Repository
{
    public static string Root { get; } = FindRoot();

    public static string Text(string relativePath) =>
        File.ReadAllText(Path.Combine(Root, relativePath.Replace('/', Path.DirectorySeparatorChar)));

    private static string FindRoot()
    {
        DirectoryInfo? directory = new(AppContext.BaseDirectory);
        while (directory is not null && !Directory.Exists(Path.Combine(directory.FullName, "shared", "rust", "tfii-client")))
        {
            directory = directory.Parent;
        }

        return directory?.FullName ?? throw new InvalidOperationException("the tests run outside the tfii repository");
    }
}
