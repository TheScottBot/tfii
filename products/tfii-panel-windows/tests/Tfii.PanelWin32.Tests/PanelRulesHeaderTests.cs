using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelTestSupport;

namespace Tfii.PanelWin32.Tests;

/// <summary>
/// The C# copies of include/tfii_panel_rules.h, its status numbers and its
/// two declarations, held to the header as it stands, so a renumbered status
/// or a changed parameter fails here rather than at run time.
/// </summary>
[TestClass]
public sealed class PanelRulesHeaderTests
{
    private const string HeaderPath = "shared/rust/tfii-drawn-panel-ffi/include/tfii_panel_rules.h";

    // How each C parameter type the header uses is marshalled: the CLR type,
    // and whether it carries [Out] or out.
    private static readonly Dictionary<string, (Type ClrType, bool IsOut)> Marshalling = new(StringComparer.Ordinal)
    {
        ["const uint8_t *"] = (typeof(byte[]), false),
        ["uint8_t *"] = (typeof(byte[]), true),
        ["size_t"] = (typeof(nuint), false),
        ["size_t *"] = (typeof(nuint).MakeByRefType(), true),
        ["uint32_t *"] = (typeof(uint).MakeByRefType(), true),
    };

    [TestMethod]
    public void EveryStatusNumberIsTheHeadersAndEveryDefineHasItsCopy()
    {
        Dictionary<string, string> defines = Regex
            .Matches(Repository.Text(HeaderPath), @"^#define (TFII_\w+) (\d+)u?\r?$", RegexOptions.Multiline)
            .ToDictionary(match => PascalName(match.Groups[1].Value["TFII_".Length..]), match => match.Groups[2].Value, StringComparer.Ordinal);
        Dictionary<string, string> copies = typeof(PanelRulesAbi)
            .GetFields(BindingFlags.Static | BindingFlags.NonPublic)
            .Where(field => field.IsLiteral)
            .ToDictionary(field => field.Name, field => Convert.ToString(field.GetRawConstantValue(), CultureInfo.InvariantCulture)!, StringComparer.Ordinal);

        Assert.IsTrue(defines.Count >= 11, "the header's defines were not found");
        CollectionAssert.AreEquivalent(defines.Keys.ToList(), copies.Keys.ToList());
        foreach ((string name, string value) in defines)
        {
            Assert.AreEqual(value, copies[name], name);
        }
    }

    [TestMethod]
    public void EachDeclarationIsCalledWithTheHeadersParametersAsCdecl()
    {
        MatchCollection declarations = Regex.Matches(
            Repository.Text(HeaderPath),
            @"^int32_t (tfii_\w+)\(([^)]*)\);",
            RegexOptions.Multiline);
        Assert.AreEqual(2, declarations.Count, "the header's declarations were not found");
        foreach (Match declaration in declarations)
        {
            string entryPoint = declaration.Groups[1].Value;
            MethodInfo call = CallFor(entryPoint);
            DllImportAttribute import = call.GetCustomAttribute<DllImportAttribute>()!;
            Assert.AreEqual(CallingConvention.Cdecl, import.CallingConvention, entryPoint);
            Assert.AreEqual(typeof(int), call.ReturnType, entryPoint);

            string[] headerParameters = declaration.Groups[2].Value
                .Split(',')
                .Select(parameter => Regex.Replace(parameter.Trim(), @"\s+", " "))
                .ToArray();
            ParameterInfo[] parameters = call.GetParameters();
            Assert.AreEqual(headerParameters.Length, parameters.Length, entryPoint);
            for (int index = 0; index < parameters.Length; index++)
            {
                Match parts = Regex.Match(headerParameters[index], @"^(?<type>.+?) (?<pointer>\*?)(?<name>\w+)$");
                Assert.IsTrue(parts.Success, headerParameters[index]);
                string cType = parts.Groups["pointer"].Value.Length > 0
                    ? parts.Groups["type"].Value + " *"
                    : parts.Groups["type"].Value;
                (Type clrType, bool isOut) = Marshalling[cType];
                string where = entryPoint + " " + parts.Groups["name"].Value;
                Assert.AreEqual(CamelName(parts.Groups["name"].Value), parameters[index].Name, where);
                Assert.AreEqual(clrType, parameters[index].ParameterType, where);
                Assert.AreEqual(isOut, parameters[index].IsOut, where);
            }
        }
    }

    private static MethodInfo CallFor(string entryPoint)
    {
        MethodInfo[] calls = typeof(NativeMethods)
            .GetMethods(BindingFlags.Static | BindingFlags.NonPublic)
            .Where(method => method.GetCustomAttribute<DllImportAttribute>()?.EntryPoint == entryPoint)
            .ToArray();
        Assert.AreEqual(1, calls.Length, entryPoint);
        return calls[0];
    }

    /// <summary><c>LENDING_NO_LENDER</c> becomes <c>LendingNoLender</c>.</summary>
    private static string PascalName(string upperSnakeName)
    {
        return string.Concat(upperSnakeName
            .Split('_')
            .Select(word => word[..1] + word[1..].ToLowerInvariant()));
    }

    /// <summary><c>provider_id_length</c> becomes <c>providerIdLength</c>.</summary>
    private static string CamelName(string lowerSnakeName)
    {
        string pascal = PascalName(lowerSnakeName.ToUpperInvariant());
        return char.ToLowerInvariant(pascal[0]) + pascal[1..];
    }
}
