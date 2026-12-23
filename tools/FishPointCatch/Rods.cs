using System;
using System.Collections.Generic;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Keep an immutable selection for each signal, including while OCR is running.
    internal sealed class Rod
    {
        public static readonly Rod Unknown = new Rod("Не определено", "");
        public readonly string Caption, Code;
        public Rod(string caption, string code) { Caption=caption; Code=code; }
    }

    internal sealed class RodTracker
    {
        static readonly Regex Selection = new Regex(
            @"^Context:ItemToHands OUT: ([0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12})/([a-z0-9][a-z0-9_.-]{0,99})/True$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        static readonly Dictionary<string,string> Types = new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase) {
            {"feeder","Фидер"}, {"spin","Спиннинг"}, {"tele","Телескопическое удилище"},
            {"carp","Карповое удилище"}, {"picker","Пикер"}, {"match","Матчевое удилище"},
            {"bolo","Болонское удилище"}, {"cast","Кастинговое удилище"}
        };
        readonly Dictionary<string,Dictionary<Guid,Rod>> models =
            new Dictionary<string,Dictionary<Guid,Rod>>(StringComparer.OrdinalIgnoreCase);
        public Rod Current { get; private set; }
        public int Session { get; private set; }

        public RodTracker() { ClearSelection(); }
        public void ClearSelection() { Current=Rod.Unknown; Session++; }

        public void Feed(string line)
        {
            if(line.StartsWith("Game server disconnected:",StringComparison.Ordinal) ||
               line.StartsWith("Product name:",StringComparison.Ordinal) ||
               (line.Length>30 && char.IsDigit(line[0]) && line.Contains(" Game server disconnected:"))) {
                ClearSelection();
                return;
            }
            if(!line.StartsWith("Context:ItemToHands OUT: ",StringComparison.Ordinal)) return;
            var m=Selection.Match(line);
            if(!m.Success) return;
            // A successful switch to a different item (e.g. a chair) invalidates the old rod.
            Current=Rod.Unknown;
            string code=m.Groups[2].Value;
            string[] parts=code.Split(new[]{'_'},3);
            string type;
            if(parts.Length<2 || parts[1].Length==0 || !Types.TryGetValue(parts[0],out type)) return;
            Guid id=new Guid(m.Groups[1].Value);
            if(id==Guid.Empty) return;
            Dictionary<Guid,Rod> copies;
            if(!models.TryGetValue(code,out copies)) models[code]=copies=new Dictionary<Guid,Rod>();
            Rod rod;
            if(!copies.TryGetValue(id,out rod)) {
                string model=parts[parts.Length-1];
                copies[id]=rod=new Rod(type+" "+model+" №"+(copies.Count+1),code);
            }
            Current=rod;
        }
    }
}
