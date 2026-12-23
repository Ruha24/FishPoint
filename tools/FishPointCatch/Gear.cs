using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    internal sealed class Gear
    {
        public string Bait="", Dip="", Rig="", Reel="", Line="", Leader="", Leadcore="", Hook="", Model="";
        public DateTime Seen;
        public DateTime BaitSeen;
        public DateTime LineSeen;
        public DateTime LineTime { get { return LineSeen==default(DateTime) ? Seen : LineSeen; } }
        public Gear WithLine(string name,DateTime when) {
            var copy=(Gear)MemberwiseClone();
            copy.Line=name;
            copy.LineSeen=when;
            return copy;
        }
        public string BaitSource="";
        public DateTime Updated { get { return BaitSeen==default(DateTime) ? Seen : BaitSeen; } }
        public Gear WithBait(string name,string source,DateTime changed) {
            var copy=(Gear)MemberwiseClone();
            if(Bait!=name) copy.Dip="";
            copy.Bait=name;
            copy.BaitSource=source;
            copy.BaitSeen=changed;
            return copy;
        }
        public bool Manual;
        public string[] Fields {
            get { return new[]{Bait,Dip,Rig,Reel,Line,Leader,Leadcore,Hook,Model}; }
        }
        public string Summary {
            get { return Bait=="" ? "Наживка не определена" : Bait; }
        }
    }

    // Screens can contain a backpack, chat, recipes and multiple rods.
    // Keep only catalog names, never arbitrary OCR text.
    internal static partial class GearReader
    {
        static readonly Dictionary<string,Dictionary<string,string>> catalog =
            new Dictionary<string,Dictionary<string,string>>();
        static readonly Regex label=new Regex(@"^(?:наживка|приманка|насадка|живец)(?:\s*№?\s*[12])?\s*[:–-]\s*(.+)$",
            RegexOptions.IgnoreCase);
        static readonly Regex manufacturer=new Regex(
            @"^(?:Nature|Smart +Bo[iIl]l[iIl]es|Old +Pal|Y[Iil]in[- ]Uistin|Handmade|Mad +Mayers)\s+",
            RegexOptions.IgnoreCase);
        static GearReader()
        {
            using(var input=Assembly.GetExecutingAssembly().GetManifestResourceStream("equipment.tsv"))
            using(var reader=new StreamReader(input,Encoding.UTF8)) {
                string line;
                while((line=reader.ReadLine())!=null) {
                    var fields=line.Split('\t');
                    string kind=fields[0],value=fields[1],key=Key(value);
                    if(kind=="line") IndexLine(value);
                    if(!catalog.ContainsKey(kind)) catalog[kind]=new Dictionary<string,string>();
                    if(key.Length>2 && !catalog[kind].ContainsKey(key)) catalog[kind][key]=value;
                }
            }
        }
        static string Key(string value)
        {
            const string rus="авекмнорстух",lat="abekmhopctyx";
            var result=new StringBuilder();
            foreach(char c in value.ToLowerInvariant().Replace('ё','е')) {
                int n=rus.IndexOf(c);
                if(n>=0) result.Append(lat[n]);
                else if(char.IsLetterOrDigit(c) || c=='/') result.Append(c);
            }
            // Common Latin / Cyrillic substitutions observed in Russian Windows OCR.
            return result.ToString().Replace("0rigpopper","origpopper")
                .Replace("soiidmateria","solidmateria").Replace("materiais","materials")
                .Replace("katafantazia","kamafantazia").Replace("kataimpu","kamaimpu")
                .Replace("etaion","etalon").Replace("mиддa","mugga")
                .Replace("pигefcarbon","purefcarbon").Replace("b1ack","black")
                .Replace("зoot","300m").Replace("11om","110m");
        }
        static string Clean(string text) {
            return Regex.Replace(text.Trim(),@"\s+[оОoOⓘℹ]+$","").Trim();
        }
        static string Find(string kind,string value) {
            string item;
            return catalog[kind].TryGetValue(Key(value),out item) ? item : "";
        }
        internal static string RigName(string value) { return Find("rig",value); }
        internal static string BaitName(string value) {
            value=manufacturer.Replace(Clean(value),"");
            string item=Find("bait",value);
            if(item!="") return item;
            // Some models have a manufacturer's prefix missing from the catalog.
            if(Regex.IsMatch(value,@"\d") && Regex.IsMatch(value,@"[a-zA-Z]")) {
                string[] words=value.Split(' ');
                for(int i=1;i<=2 && i<words.Length-1;i++) {
                    string suffix=string.Join(" ",words.Skip(i));
                    if(Key(suffix).Length<8) continue;
                    item=Find("bait",suffix);
                    if(item!="") return item;
                }
            }
            return "";
        }
        static string Labeled(string text) {
            var match=label.Match(text);
            if(!match.Success) return "";
            var parts=match.Groups[1].Value.Split('+').Select(BaitName).ToArray();
            return parts.Length<=2 && parts.All(v=>v!="") ? string.Join(" + ",parts) : "";
        }
        static string Unique(IEnumerable<string> names) {
            var values=names.Where(v=>!string.IsNullOrEmpty(v)).Distinct().Take(2).ToList();
            return values.Count==1 ? values[0] : "";
        }
        public static string CardBait(IEnumerable<Row> rows) {
            return Unique(rows.Select(r=>Labeled(r.Text.Trim())));
        }
        static bool ModelMatch(string text,string suffix) {
            string v=Key(text);
            if(!v.EndsWith(suffix,StringComparison.Ordinal))
                v=Key(Regex.Replace(text,@"\s+(?:red|acid|orange|white)$","",RegexOptions.IgnoreCase));
            return v.EndsWith(suffix,StringComparison.Ordinal) ||
                   v.Replace('o','0').EndsWith(suffix.Replace('o','0'),StringComparison.Ordinal);
        }
        static string Part(string kind,string labelText,List<Row> rows) {
            var matches=new List<string>();
            string prefix=@"^"+labelText+@"(?:\s*[:–—-]\s*|\s+|$)";
            for(int i=0;i<rows.Count;i++) {
                string text=Regex.Replace(Clean(rows[i].Text),prefix,"",RegexOptions.IgnoreCase);
                if(text.Length==0 || text.Length>130) continue;
                string item=Find(kind,text);
                if(item=="" && i+1<rows.Count && Near(rows[i],rows[i+1]))
                    item=Find(kind,text+" "+Clean(rows[i+1].Text));
                if(item!="") matches.Add(item);
            }
            return Unique(matches);
        }
        public static Gear Read(IEnumerable<Row> rows,Rod rod,DateTime seen)
        {
            if(rod==Rod.Unknown) return null;
            var parts=rows as List<Row> ?? rows.ToList();
            var lines=parts.Select(r=>Clean(r.Text)).Where(s=>s.Length>0 && s.Length<130).ToList();
            string all=string.Join("\n",lines).ToLowerInvariant();
            if(!all.Contains("оснастк") && !all.Contains("разобрать")) return null;
            if(!new[]{"разобрать","взять в руки","сила фр","изменить","строй","диаметр","квивертип"}.Any(all.Contains)) return null;
            string suffix=Key(rod.Code.Split('_').Last());
            if(suffix.Length<3 || !lines.Any(s=>ModelMatch(s,suffix))) return null;
            var models=lines.Concat(lines.Zip(lines.Skip(1),(a,b)=>a+" "+b))
                .Select(s=>Find("rod",s)).Where(s=>s!="").Distinct().ToList();
            if(models.Any(m=>!ModelMatch(m,suffix)) || models.Count>1) return null;
            var result=new Gear {Seen=seen,Model=Unique(models)};
            result.Rig=Part("rig","оснастка",parts);
            result.Hook=Part("hook","крючок",parts);
            result.Reel=Part("reel","катушка",parts);
            result.Line=ReadLine(parts);
            result.Leader=Part("leader","поводок",parts);
            result.Leadcore=Part("leadcore","лидкор",parts);
            if(result.Leader=="") result.Leader=Unique(lines.Select((s,i)=>
                i>0 && lineLabel.IsMatch(lines[i-1]) ? "" : Regex.Match(s,
                @"^(?:поводок\s*[:–-]?\s*)?((?:плет[её]ный шнур|нейлон|флюорокарбон)\s+\d{1,3}(?:[.,]\d{1,2})?\s*кг)$",
                RegexOptions.IgnoreCase).Groups[1].Value));
            var baits=new List<string>();
            var dips=new List<string>();
            for(int i=0;i<lines.Count;i++) {
                string s=lines[i],next=i+1<lines.Count ? lines[i+1] : "";
                if(Regex.IsMatch(s,@"^(?:дип\s*[:–-]|mad mayers )",RegexOptions.IgnoreCase)
                   || (i>0 && Regex.IsMatch(lines[i-1],@"^дип\s*:?$",RegexOptions.IgnoreCase))
                   || Regex.IsMatch(next,@"^(?:тип\s*:\s*)?дип\b",RegexOptions.IgnoreCase)) {
                    dips.Add(Find("dip",Regex.Replace(s,@"^(?:дип\s*[:–-]|mad mayers )\s*","",RegexOptions.IgnoreCase)));
                    continue;
                }
                string bait=Labeled(s);
                if(bait=="") {
                    bool context=manufacturer.IsMatch(s) || Regex.IsMatch(next,
                        @"^(?:тип\s*:|(?:воблер|блесна|топвотер|насекомые|живец|черви|бойлы)\b)",RegexOptions.IgnoreCase)
                        || (i>0 && Regex.IsMatch(lines[i-1],@"^(?:наживка|приманка|насадка|живец)\s*:?$",RegexOptions.IgnoreCase));
                    if(context || (Regex.IsMatch(s,@"[a-zA-Z]") && Regex.IsMatch(s,@"\d"))) bait=BaitName(s);
                }
                if(bait!="") baits.Add(bait);
            }
            result.Dip=Unique(dips);
            if(baits.Count==1 || (baits.Count==2 && !baits.Any(b=>b.Contains(" + "))))
                result.Bait=string.Join(" + ",baits);
            return result;
        }
    }

    internal sealed class GearMemory
    {
        readonly Dictionary<Rod,Gear> saved=new Dictionary<Rod,Gear>();
        Rod pendingRod;
        Gear pending;
        public Gear Get(Rod rod) {
            Gear gear;
            return saved.TryGetValue(rod,out gear) ? gear : null;
        }
        public void Clear() { saved.Clear(); ForgetFrame(); }
        public void Expire(DateTime now) {
            var cutoff=now.AddDays(-1);
            if(pending!=null && pending.Seen<=cutoff) ForgetFrame();
            foreach(var pair in saved.ToArray()) {
                var g=pair.Value;
                if(g.Manual) continue;
                if(g.Seen<=cutoff && g.Updated<=cutoff && g.LineTime<=cutoff) saved.Remove(pair.Key);
                else if(g.Seen<=cutoff) {
                    // Смена наживки не продлевает срок хранения остальной оснастки.
                    var fresh=new Gear();
                    if(g.Updated>cutoff) fresh=fresh.WithBait(g.Bait,g.BaitSource,g.Updated);
                    if(g.LineTime>cutoff) fresh=fresh.WithLine(g.Line,g.LineTime);
                    saved[pair.Key]=fresh;
                } else if(g.Line!="" && g.LineTime<=cutoff) saved[pair.Key]=g.WithLine("",default(DateTime));
            }
        }
        public void ClearAutomatic() {
            foreach(var rod in saved.Where(v=>!v.Value.Manual).Select(v=>v.Key).ToList()) saved.Remove(rod);
        }
        public void ForgetFrame() { pending=null; pendingRod=null; }
        public void Set(Rod rod,Gear value) {
            ForgetFrame();
            if(value==null) saved.Remove(rod); else if(rod!=Rod.Unknown) saved[rod]=value;
        }
        public bool Quick(Rod rod,string name,string source,DateTime changed) {
            var prev=Get(rod)??new Gear();
            if(rod==Rod.Unknown || prev.Manual || changed<prev.Updated) return false;
            Set(rod,prev.WithBait(name,source,changed));
            return prev.Bait!=name || prev.BaitSource!=source;
        }
        public bool Observe(Rod rod,Gear gear) {
            var prev=Get(rod);
            if(gear==null || rod==Rod.Unknown || (prev!=null && prev.Manual)) { ForgetFrame(); return false; }
            bool pair=pending!=null && pendingRod==rod && gear.Seen>=pending.Seen
                && (gear.Seen-pending.Seen).TotalSeconds<6;
            var first=pending;
            pendingRod=rod;
            pending=gear;
            // Леску подтверждаем независимо от наживки. Не переносим результат
            // между экземплярами и не меняем уже снятый снимок данных поимки.
            string line=prev==null ? "" : prev.Line;
            DateTime lineSeen=prev==null ? default(DateTime) : prev.LineTime;
            if(gear.Line!="") {
                if(pair && first.Line==gear.Line) {
                    line=gear.Line;
                    lineSeen=gear.Seen;
                } else if(prev!=null && prev.Line!=gear.Line) {
                    line="Проверяется";
                    lineSeen=gear.Seen;
                }
            }
            if(!pair || first.Bait!=gear.Bait) {
                if(prev!=null && prev.Bait!=gear.Bait) {
                    saved.Remove(rod);
                    prev=null;
                }
                if(line!="" && (prev==null || line!=prev.Line)) {
                    saved[rod]=(prev??new Gear {Seen=gear.Seen}).WithLine(line,lineSeen);
                    return true;
                }
                return false;
            }
            // Unstable secondary fields should not prevent two matching bait readings.
            var confirmed=new Gear { Seen=gear.Seen, Bait=gear.Bait,
                Dip=first.Dip==gear.Dip ? gear.Dip : "", Rig=first.Rig==gear.Rig ? gear.Rig : "",
                Reel=first.Reel==gear.Reel ? gear.Reel : "", Line=line, LineSeen=lineSeen,
                Leader=first.Leader==gear.Leader ? gear.Leader : "", Leadcore=first.Leadcore==gear.Leadcore ? gear.Leadcore : "",
                Hook=first.Hook==gear.Hook ? gear.Hook : "", Model=first.Model==gear.Model ? gear.Model : "" };
            saved[rod]=confirmed;
            return prev==null || !prev.Fields.SequenceEqual(confirmed.Fields);
        }
    }
}
