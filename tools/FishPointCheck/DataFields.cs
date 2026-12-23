using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace FishPointCheck
{
    internal static class DataFields
    {
        const string Keys = "fish|fishName|species|weight|weightKg|weightGrams|fishWeight|length|trophy|catchTime|caughtAt|catchCount|bait|lure|hook|rod|reel|rig|clip|depth|coordinates|coords|position|latitude|longitude|location|waterbody|waterbodyName|mapName|weather|temperature|waterTemperature|airTemperature|pressure|wind|windSpeed|windDirection|rain|gameTime|silver|gold|price|reward|xp|level|energy|hunger|comfort|corf|keepnet|order|orderPrice|expires|рыба|вес|масса|длина|улов|наживка|приманка|крючок|удилище|катушка|оснастка|клипса|глубина|координаты|водоём|водоем|локация|погода|температура|давление|ветер|серебро|цена|опыт|энергия|садок";
        static readonly Regex FieldName = new Regex("^(?:" + Keys + ")$", RegexOptions.IgnoreCase);
        static readonly Regex Line = new Regex(@"^(?:\[(?:RF4|Game|Catch)\] )?(" + Keys + @")\s*[:=]\s*(.{1,90})$", RegexOptions.IgnoreCase);
        static readonly Regex Plain = new Regex(@"^[\p{L}\d +.,:№%°×'""()_/\[\]-]{1,90}$");
        static readonly Regex Private = new Regex(@"token|passw|парол|логин|login|secret|account|sender|steamid|chat|mail|auth|session|nickname|user|cookie|profile|https?[:/]|@|\d{12,}|[0-9a-f-]{24,}",RegexOptions.IgnoreCase);
        static readonly Regex Setting = new Regex(@"^[A-Za-z0-9_-]{1,45}$");
        static readonly Regex Section = new Regex(@"^(version|protocol|input|graphics|appearance|audio|video)(\.|$)");

        public static void ReadLine(string line, Report report)
        {
            if (line.Length > 150 || (line.IndexOf(':') < 0 && line.IndexOf('=') < 0)) return;
            Match m = Line.Match(line);
            if (m.Success) SaveField(m.Groups[1].Value, m.Groups[2].Value, report);
        }

        static void SaveField(string key, string value, Report r)
        {
            if (!Plain.IsMatch(value) || Private.IsMatch(value)) return;
            r.Note("Поле", key + " = " + value, !r.History);
            r.Count("Поле  " + key);
        }

        public static void ReadFile(string name, byte[] bytes, Report r)
        {
            if (bytes.Length == 0) return;
            Encoding encoding = Encoding.UTF8;
            if (bytes.Length >= 2 && bytes[0] == 255 && bytes[1] == 254) encoding = Encoding.Unicode;
            else if (bytes.Length >= 2 && bytes[0] == 254 && bytes[1] == 255) encoding = Encoding.BigEndianUnicode;
            else if (Array.IndexOf(bytes, (byte)0, 0, Math.Min(bytes.Length, 1024)) >= 0) return;
            string body = encoding.GetString(bytes).TrimStart('\uFEFF',' ','\r','\t','\n');
            if (body.Length == 0) return;
            if (body[0] != '{' && body[0] != '[') {
                if (name.EndsWith(".txt", StringComparison.OrdinalIgnoreCase))
                    foreach (string l in body.Split('\n')) ReadLine(l.Trim(), r);
                return;
            }
            object json;
            try {
                json = new JavaScriptSerializer { RecursionLimit = 32, MaxJsonLength = 2097152 }.DeserializeObject(body);
            } catch (ArgumentException) { return; }
              catch (InvalidOperationException) { return; }
              catch (FormatException) { return; }
            switch (name.ToLowerInvariant()) {
                case "crafting.dat":
                    var names = json as object[];
                    if (names == null) return;
                    r.Note("Крафт", "Названий в списке: " + names.Length, !r.History);
                    foreach (object v in names) {
                        string title = v as string;
                        if (title != null && !Private.IsMatch(title) && Plain.IsMatch(title))
                            r.Note("Крафт", title, false);
                    }
                    break;
                case "preferences.dat":
                    var prefs = json as Dictionary<string,object>;
                    object help;
                    if (prefs == null || !prefs.TryGetValue("help", out help) || !(help is object[])) return;
                    int total = 0;
                    foreach (object item in (object[])help) {
                        var hint = item as Dictionary<string,object>;
                        object count, id;
                        if (hint == null || !hint.TryGetValue("viewCount", out count) || !(count is int)) continue;
                        total += (int)count;
                        if (hint.TryGetValue("id", out id) && id as string == "hint.sellfish")
                            r.Note("Подсказки", "Показы подсказки о продаже рыбы: " + count, false);
                    }
                    r.Note("Подсказки", "Всего подсказок: " + ((object[])help).Length + ", показов: " + total, false);
                    break;
                default:
                    int budget = 10000;
                    Walk(json, "", "", name.Equals("Settings.dat", StringComparison.OrdinalIgnoreCase), r, ref budget);
                    break;
            }
        }

        static void Walk(object obj, string path, string field, bool settings, Report r, ref int budget)
        {
            if (--budget < 0 || obj == null) return;
            var dict = obj as Dictionary<string,object>;
            if (dict != null) {
                foreach (var p in dict) {
                    if (budget <= 0) break;
                    bool chatOptions = settings && path == "appearance" && p.Key == "chat";
                    if ((!chatOptions && Private.IsMatch(p.Key)) || (!Setting.IsMatch(p.Key) && !FieldName.IsMatch(p.Key))) continue;
                    string next = path.Length == 0 ? p.Key : path + "." + p.Key;
                    Walk(p.Value, next, p.Key, settings, r, ref budget);
                }
            } else if (obj is object[]) {
                foreach (var v in (object[])obj) {
                    if (budget <= 0) break;
                    Walk(v, path, field, settings, r, ref budget);
                }
            } else {
                string val = Convert.ToString(obj, CultureInfo.InvariantCulture);
                if (settings) {
                    if (!(obj is string) && Section.IsMatch(path) && val.Length < 25)
                        r.Note("Настройки", path + " = " + val, false);
                } else if (FieldName.IsMatch(field)) SaveField(field, val, r);
                else if (Regex.IsMatch(path, @"(?:^|\.)(?:coordinates|position|coords)\.[xyz]$", RegexOptions.IgnoreCase) && !(obj is string))
                    SaveField("position." + field, val, r);
            }
        }
    }
}
