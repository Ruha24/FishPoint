using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    internal static partial class GearReader
    {
        // Отдельный ключ для лесок: обычный Key стирает точку между 2 и 5.
        static readonly Regex pounds=new Regex(
            @"(?<n>[0-9Зз]+(?:\s*[.,]\s*[0-9Зз]+)?)\s*[lLiIіІ|1]\s*[bBвВьЬбБ8](?![a-zа-я])",
            RegexOptions.CultureInvariant);
        static readonly Regex lineLabel=new Regex(
            @"^(?:основная\s+)?(?:леска|плет[её]ный шнур|шнур|main line)(?:\s*[:–—-]\s*|\s+|$)",
            RegexOptions.IgnoreCase);
        static readonly Regex lineLoad=new Regex(
            @"(?<![\d.,])(\d+(?:\s*[.,]\s*\d+)?)\s*([кk]\s*[гg]|г|g)(?!\p{L})",
            RegexOptions.IgnoreCase);
        static readonly Regex brand=new Regex(
            @"^(?:express fishing|simmons|snake|solid materials|syberia)\s+",RegexOptions.IgnoreCase);
        static readonly Dictionary<string,string> lineModels=new Dictionary<string,string>();
        static readonly Dictionary<string,string> lineFamilies=new Dictionary<string,string>();

        static readonly Regex lineHint=new Regex(
            @"леск[аи]|плет[её]ный шнур|super (?:line|braid)|mono (?:original|ss)|fluorocarbon|(?:micro|power|ultra|heavy|hipower) (?:line|braid|carbon|nylon)|devilbraid|extrasilk|invisible|hybrid|indiana",
            RegexOptions.IgnoreCase);

        // Мелкая маркировка LB часто пропадает при распознавании всего окна.
        // Повторно читаем фрагмент того же кадра, без нового захвата экрана.
        internal static Gear ReadSetup(List<Row> rows,Rod rod,DateTime seen,Bitmap frame,Reader reader) {
            var gear=Read(rows,rod,seen);
            if(gear==null || gear.Line!="") return gear;
            var candidates=new HashSet<string>();
            foreach(var r in rows.Where(row=>lineHint.IsMatch(row.Text)).Take(3)) {
                double h=Math.Max(12,r.H);
                var area=Rectangle.Intersect(new Rectangle(Point.Empty,frame.Size),
                    Rectangle.Ceiling(new RectangleF((float)(r.X-h),(float)(r.Y-h),
                        (float)Math.Max(26*h,r.W+10*h),(float)(5.5*h))));
                if(area.Width<32 || area.Height<16) continue;
                using(var crop=frame.Clone(area,frame.PixelFormat)) {
                    string line=ReadLine(reader.ReadRows(crop,true));
                    if(line!="") candidates.Add(line);
                }
            }
            if(candidates.Count>0) gear.Line=candidates.Count==1 ? candidates.First() : "Неоднозначно";
            else if(rows.Any(r=>lineLabel.IsMatch(Clean(r.Text)))) gear.Line="Не распознана";
            return gear;
        }

        static string Rating(Match m) {
            return Regex.Replace(m.Groups["n"].Value,@"\s","").Replace(',','.').Replace('з','3').Replace('З','3');
        }
        static string LineKey(string prefix,Match m) {
            return Key(prefix).Replace("1ine","line").Replace("iine","line").Replace("0riginal","original")
                +"#"+Rating(m);
        }
        static void IndexLine(string item) {
            var m=pounds.Match(item);
            if(!m.Success) return;
            string family=item.Substring(0,m.Index+m.Length);
            foreach(var prefix in new[]{item.Substring(0,m.Index),brand.Replace(item.Substring(0,m.Index),"")}) {
                string key=LineKey(prefix,m);
                string old;
                lineFamilies[key]=lineFamilies.TryGetValue(key,out old) && old!=family ? "" : family;
                lineModels[key+"#"+Key(item.Substring(m.Index+m.Length))]=item;
            }
        }
        static string NamedLine(string text,out string family) {
            family="";
            var m=pounds.Match(text);
            if(!m.Success) return "";
            string key=LineKey(text.Substring(0,m.Index),m);
            string name;
            if(!lineFamilies.TryGetValue(key,out name) || name=="") return "";
            family=name;
            string full;
            return lineModels.TryGetValue(key+"#"+Key(text.Substring(m.Index+m.Length)),out full) ? full : name;
        }
        static bool Near(Row a,Row b) {
            double h=Math.Max(a.H,b.H);
            return (Math.Abs(a.Y-b.Y)<h*0.65 && b.X>=a.X && b.X-a.X-a.W<8*h)
                || (b.Y>a.Y && b.Y-a.Y<2.6*h && Math.Abs(b.X-a.X)<4*h);
        }
        // Не принимаем за леску прочность поводка, удилища или фрикциона.
        static string ReadLine(List<Row> rows) {
            var names=new Dictionary<string,string>();
            var weights=new HashSet<string>();
            for(int i=0;i<rows.Count;i++) {
                var r=rows[i];
                string raw=Clean(r.Text);
                if(raw.Length>150 || !Regex.IsMatch(raw,@"\p{L}")) continue;
                bool labeled=lineLabel.IsMatch(raw);
                if(!labeled && i>0 && Near(rows[i-1],r) &&
                    Regex.IsMatch(Clean(rows[i-1].Text),@"^(?:поводок|лидкор|leader|leadcore)\s*:?$",RegexOptions.IgnoreCase))
                    continue;
                string text=lineLabel.Replace(raw,"");
                for(int j=i;j<Math.Min(i+3,rows.Count);j++) {
                    if(j!=i) {
                        if(!Near(rows[j-1],rows[j])) break;
                        text=(text+" "+Clean(rows[j].Text)).Trim();
                    }
                    if(Regex.IsMatch(text,@"поводок|лидкор|фрикцион|удилище|крючок|leader|leadcore",RegexOptions.IgnoreCase)) break;
                    string family;
                    string name=NamedLine(text,out family);
                    if(name!="") {
                        string previous;
                        if(!names.TryGetValue(family,out previous) || previous.Length<name.Length) names[family]=name;
                        break;
                    }
                    if(labeled) {
                        var value=lineLoad.Match(text);
                        if(value.Success && !value.NextMatch().Success) {
                            string n=Regex.Replace(value.Groups[1].Value,@"\s","").Replace('.',',');
                            weights.Add(n+(value.Groups[2].Value.Length==1 ? " г" : " кг"));
                            break;
                        }
                    }
                    if(pounds.IsMatch(text)) break;
                }
            }
            if(names.Count>1 || weights.Count>1) return "Неоднозначно";
            if(names.Count==1) return names.Values.First();
            return weights.Count==1 ? weights.First() : "";
        }
    }
}
