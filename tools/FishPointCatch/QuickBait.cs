using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // One frame of a possible quick menu. Do not retain the bitmap or unrelated OCR rows.
    internal sealed class BaitFrame
    {
        static readonly Regex excluded=new Regex(
            @"^(?:рюкзак|магазин|садок|разобрать|купить|продать|прикормочная смесь|изготовление|рецепты|взять в руки|оснастка|каталог|рынок)\b",
            RegexOptions.IgnoreCase);
        static readonly Regex heading=new Regex(
            @"^(?:(?:выбор|смена|выбрать|сменить|заменить)\s+)?(?:наживк[аиу]|приманк[аиу]|насадк[аиу]|живец|живца|наживки и приманки)\s*[:.]?$",
            RegexOptions.IgnoreCase);
        static readonly Regex message=new Regex(
            @"^(?:(?:установлена|выбрана|заменена|текущая|новая|используется|надета)\s+)?(?:наживка|приманка|насадка|живец)(?:\s+(?:изменена|заменена|установлена|выбрана)(?:\s+на)?)?\s*(?:[:—–-]\s*|\s+на\s+)(.+)$",
            RegexOptions.IgnoreCase);
        static readonly Regex count=new Regex(@"\s*(?:\(\d+\)|\d+\s*шт\.?|[xх×]\s*\d+)$",RegexOptions.IgnoreCase);
        public readonly DateTime Seen;
        public readonly bool Menu, Blocked;
        public readonly string Notice;
        readonly Rectangle noticeBox;
        readonly List<KeyValuePair<Row,string>> items=new List<KeyValuePair<Row,string>>();
        public BaitFrame(List<Row> rows,DateTime seen)
        {
            Seen=seen;
            bool header=false;
            var labels=new List<string>();
            foreach(var r in rows) {
                string text=r.Text.Trim();
                if(excluded.IsMatch(text)) { Blocked=true; return; }
                if(heading.IsMatch(text)) { header=true; continue; }
                var match=message.Match(text);
                if(match.Success) {
                    var parts=match.Groups[1].Value.Split('+').Select(Name).ToArray();
                    labels.Add(parts.Length<=2 && parts.All(p=>p!="") ? string.Join(" + ",parts) : "");
                    noticeBox=Rectangle.Ceiling(new RectangleF((float)r.X,(float)r.Y,(float)r.W,(float)r.H));
                    continue;
                }
                if(text.Length<3 || text.Length>90 || text.Contains(":")) continue;
                string name=Name(text);
                if(name!="") items.Add(new KeyValuePair<Row,string>(
                    new Row("",r.X,r.Y,r.W,r.H),name));
            }
            // A full grid can be visible even when OCR misses the heading.
            Menu=header || (items.Select(i=>i.Value).Distinct().Count()>=3 &&
                items.Any(a=>items.Any(b=>Math.Abs(a.Key.Y-b.Key.Y)<a.Key.H &&
                    Math.Abs(a.Key.X-b.Key.X)>5*a.Key.H)));
            if(!Menu && labels.Count==1 && items.Count==0 && labels[0]!="") Notice=labels[0];
        }
        static string Name(string text) {
            return GearReader.BaitName(count.Replace(text.Trim(),"").Trim(' ','.','«','»','"'));
        }
        // A short-lived notification may already have vanished before the next poll.
        // Check just the same label again at a different scale and contrast.
        public bool VerifyNotice(Bitmap bitmap,Reader reader) {
            if(Notice==null) return false;
            var box=noticeBox;
            box.Inflate(box.Height,Math.Max(5,box.Height/2));
            box.Intersect(new Rectangle(Point.Empty,bitmap.Size));
            if(box.Width<12 || box.Height<8) return false;
            using(var crop=bitmap.Clone(box,PixelFormat.Format32bppArgb))
                return new BaitFrame(reader.ReadRows(crop,true),Seen).Notice==Notice;
        }
        public string Hit(Point point) {
            if(!Menu) return null;
            // Labels are near the bottom of tiles. For a vertical list restrict to the text row.
            var hits=new List<string>();
            foreach(var item in items) {
                var r=item.Key;
                double h=Math.Max(8,r.H);
                bool tile=items.Any(i=>Math.Abs(i.Key.Y-r.Y)<h && Math.Abs(i.Key.X-r.X)>5*h);
                double right=r.X+(tile ? Math.Max(12*h,r.W) : r.W+h);
                foreach(var other in items)
                    if(Math.Abs(other.Key.Y-r.Y)<h && other.Key.X>r.X)
                        right=Math.Min(right,other.Key.X-h-1);
                double top=r.Y-(tile ? 9*h : 0.15*h);
                if(point.X>=r.X-h && point.X<=right && point.Y>=top && point.Y<=r.Y+(tile ? 1.5 : 1.15)*h)
                    hits.Add(item.Value);
            }
            return hits.Count==1 ? hits[0] : null;
        }
    }

    internal sealed class QuickBait
    {
        public const string MenuSource="Быстрое меню (по щелчку)";
        public const string NoticeSource="Подпись в игре (OCR)";
        BaitFrame menu,prior;
        DateTime click;
        Point point;
        int closed;
        public bool Active { get { return menu!=null || click!=default(DateTime) || (prior!=null && prior.Notice!=null); } }
        public void Reset() {
            menu=prior=null;
            click=default(DateTime);
            point=Point.Empty;
            closed=0;
        }
        public void Click(Point position,DateTime when) {
            point=position;
            click=when;
            closed=0;
        }
        // A click can arrive while the last visible menu frame is still being processed.
        public bool Feed(BaitFrame frame,Rod rod,GearMemory memory,bool verified=false) {
            if(frame.Blocked || rod==Rod.Unknown) { Reset(); return false; }
            if(frame.Notice!=null && (verified || (prior!=null && prior.Notice==frame.Notice &&
               (frame.Seen-prior.Seen).TotalSeconds<2))) {
                Reset();
                return memory.Quick(rod,frame.Notice,NoticeSource,frame.Seen);
            }
            prior=frame;
            if(click!=default(DateTime) && (frame.Seen-click).TotalSeconds>1.8) Reset();
            if(frame.Menu) {
                if(click==default(DateTime) || frame.Seen<=click) menu=frame;
                else if((frame.Seen-click).TotalMilliseconds>450) {
                    Reset(); menu=frame;
                }
                closed=0;
                return false;
            }
            if(frame.Seen<=click) return false;
            if(menu==null || click==default(DateTime) || (click-menu.Seen).TotalSeconds>1 ||
               click<menu.Seen) { menu=null; return false; }
            if(++closed<2) return false;
            string item=menu.Hit(point);
            DateTime chosen=click;
            Reset();
            return item!=null && memory.Quick(rod,item,MenuSource,chosen);
        }
    }
}
