using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;

namespace FishPointCatch
{
    // Один запуск из FishPoint. План обхода не отправляет ввод в Windows.
    internal sealed class PassScan
    {
        internal sealed class Page
        {
            public Rectangle Bar;
            public int Branch,Score;
            public int Total { get { return Branch==1?42:29; } }
            public int Cost(int id) { return id<=9?1:id<=(Branch==1?27:23)?2:3; }
            public Point Scroll,Back,Base,Extra;
            int calendarY;
            public readonly SortedDictionary<int,int> Rows=new SortedDictionary<int,int>();
            public readonly Dictionary<int,Point> Links=new Dictionary<int,Point>();
            public Point Close,Exit;
            public bool Outside;
            public int Card;
            public int Thumb=-1;
            public bool Bottom,EmptyWeight;
            public int ThumbHeight;
            public readonly List<double> FishY=new List<double>();
            public string[] Fish=new string[0];
            public string Message;
            public string Key {
                get { return Outside ? "outside" : Card!=0 ? "card"+Card+"|"+Thumb+"|"+Bottom+"|"+EmptyWeight+"|"+Message+"|"+string.Join("\t",Fish)
                    : Branch==0 ? "calendar" : Message+"|"+string.Join(",",Rows.Keys); }
            }

            static bool Title(List<Row> rows) {
                return rows.Any(r=>r.Text.Trim().Equals("Новогодние задания",StringComparison.OrdinalIgnoreCase));
            }

            static bool Colored(Bitmap b,int x,int y,bool red) {
                if(x<0 || y<0 || x>=b.Width || y>=b.Height) return false;
                var c=b.GetPixel(x,y);
                return red ? c.R>125 && c.R>2*c.G && c.R>2*c.B :
                    c.B>100 && c.B>2*c.R && c.G>65 && c.G<c.B;
            }

            // Синяя и красная шапки календарей на одной высоте по обе
            // стороны от приглашения. Положение карточки зависит от её ширины.
            static Point Calendar(Bitmap b,int y,bool red) {
                int begin=red?b.Width/2:0,end=red?b.Width:b.Width/2;
                int best=0,center=0;
                for(int x=begin;x<end;x++) {
                    if(!Colored(b,x,y,red)) continue;
                    int left=x;
                    while(x<end && Colored(b,x,y,red)) x++;
                    if(x-left>best) { best=x-left; center=(left+x)/2; }
                }
                if(best<110 || best>b.Width/3) return Point.Empty;
                return new Point(center,y+(int)(best*0.6));
            }

            static bool CloseIcon(Bitmap image,Point center,double scale) {
                int radius=(int)Math.Round(6*scale);
                if(center.X+radius>=image.Width || center.Y-radius<0 ||
                   center.Y+radius>=image.Height || center.X-radius<0) return false;
                int light=0;
                for(int d=-radius;d<=radius;d++) {
                    if(image.GetPixel(center.X+d,center.Y+d).G>105) light++;
                    if(image.GetPixel(center.X+d,center.Y-d).G>105) light++;
                }
                return light>=3*radius;
            }

            // Координаты в приведённой к 1198×766 карточке. Светлый бегунок
            // справа заканчивается на одной высоте у обеих веток.
            internal void ReadThumb(Bitmap normal) {
                int longest=0;
                for(int x=1172;x<=1179;x++) {
                    int start=-1;
                    for(int y=108;y<=749;y++) {
                        var c=normal.GetPixel(x,y);
                        if(c.R>160 && c.G>160 && c.B>160 && y<749) {
                            if(start<0) start=y;
                        } else if(start>=0) {
                            if(y-start>=16 && y-start>longest) {
                                longest=y-start;
                                ThumbHeight=longest;
                                Thumb=start;
                                Bottom=y>=742;
                            }
                            start=-1;
                        }
                    }
                }
            }

            static Page Detail(Bitmap image,Reader reader,int card,int branch,Rectangle bar) {
                double scale=bar.Width/929.0;
                int w=(int)Math.Round(1198*scale),h=(int)Math.Round(766*scale);
                if(w>=image.Width || h>=image.Height) return null;
                var rect=new Rectangle((image.Width-w)/2,(image.Height-h)/2,w,h);
                var close=new Point(rect.Right,rect.Top);
                if(!CloseIcon(image,close,scale)) return null;
                using(var region=image.Clone(rect,image.PixelFormat))
                using(var normal=new Bitmap(region,1198,766)) {
                    var rows=reader.ReadRows(normal);
                    bool identified=PassCard.Expected(rows,branch,card);
                    if(!identified) {
                        using(var heading=normal.Clone(new Rectangle(0,0,810,46),normal.PixelFormat)) {
                            var titleRows=reader.ReadRows(heading);
                            if(PassCard.Expected(titleRows,branch,card)) {
                                rows.RemoveAll(r=>r.Y<45);
                                rows.AddRange(titleRows);
                                identified=true;
                            }
                        }
                    }
                    if(!identified) return null;
                    string message=PassCard.Read(rows);
                    string prefix="pass\t"+(branch==1?"extra":"base")+"\t"+card+"\t";
                    if(message!=null && !message.StartsWith(prefix,StringComparison.Ordinal)) return null;
                    var page=new Page {Branch=branch,Bar=bar,Close=close,Card=card,Message=message,
                        Scroll=new Point(rect.Left+w/2,rect.Top+h*3/4)};
                    page.Fish=PassCard.FishRows(rows,108,page.FishY).ToArray();
                    page.EmptyWeight=PassCard.EmptyWeight(rows);
                    page.ReadThumb(normal);
                    return page;
                }
            }

            // У всего пасса чёрный крестик на зелёной шапке. У отдельного
            // задания другой, светлый знак. Проверяем обе диагонали и фон.
            internal static Point FindExit(Bitmap image,double scale) {
                int inset=(int)Math.Round(40*scale);
                if(inset<16 || inset>=image.Width/2 || inset>=image.Height/2) return Point.Empty;
                var p=new Point(image.Width-inset,inset);
                int dark=0,green=0;
                for(int i=-8;i<=8;i++) {
                    int d=(int)Math.Round(i*scale);
                    foreach(int y in new[]{p.Y+d,p.Y-d}) {
                        var c=image.GetPixel(p.X+d,y);
                        if(c.R<42 && c.G<48 && c.B<42) dark++;
                    }
                }
                int r=(int)Math.Round(14*scale);
                foreach(var d in new[]{new Point(r,0),new Point(-r,0),new Point(0,r),new Point(0,-r)}) {
                    var c=image.GetPixel(p.X+d.X,p.Y+d.Y);
                    if(c.G>72 && c.G>2*c.R && c.G>c.B) green++;
                }
                return dark>=28 && green==4?p:Point.Empty;
            }

            public static Page Read(Bitmap image,Reader reader,int card=0,int branch=0,Rectangle bar=default(Rectangle),bool checkExit=false) {
                if(card!=0) return Detail(image,reader,card,branch,bar);
                var rows=reader.ReadRows(image);
                if(checkExit) {
                    int kind;
                    if(Title(rows) || PassCard.Visible(rows) || !PassOverview.Banner(image,out kind).IsEmpty ||
                       !FindExit(image,bar.Width/929.0).IsEmpty) return null;
                    return new Page { Outside=true };
                }
                if(!Title(rows)) return null;
                var page=new Page();
                var invite=rows.FirstOrDefault(r=>r.Text.Trim().Equals("ПРИГЛАШЕНИЕ",StringComparison.OrdinalIgnoreCase));
                if(invite!=null && Math.Abs(invite.X+invite.W/2-image.Width/2)<invite.W/2) {
                    page.calendarY=(int)Math.Round(invite.Y-invite.H*0.55);
                    page.Base=Calendar(image,page.calendarY,false);
                    page.Extra=Calendar(image,page.calendarY,true);
                    if(page.Base.IsEmpty || page.Extra.IsEmpty ||
                       Math.Abs(page.Base.X+page.Extra.X-image.Width)>image.Width/30) return null;
                    return page;
                }
                page.Message=PassOverview.Read(rows,image,reader,page);
                if(page.Message==null || page.Rows.Count<2 || page.Scroll.X>=image.Width) return null;
                bar=page.Bar;
                double scale=bar.Width/930.0;
                page.Back=new Point(bar.Left-(int)Math.Round(64*scale),bar.Top+(int)Math.Round(19*scale));
                page.Exit=FindExit(image,bar.Width/929.0);
                return page;
            }

            public bool Matches(Bitmap image,Point target,bool wheel) {
                if(target.X<1 || target.Y<1 || target.X>=image.Width || target.Y>=image.Height) return false;
                if(Card!=0) return (wheel ? target==Scroll : target==Close) && CloseIcon(image,Close,Bar.Width/929.0);
                if(Branch==0) return !wheel && (target==Base || target==Extra) &&
                    Calendar(image,calendarY,false)==Base && Calendar(image,calendarY,true)==Extra;
                int kind;
                if(PassOverview.Banner(image,out kind)!=Bar || kind!=Branch) return false;
                if(wheel) return target==Scroll;
                if(target==Exit) return !Exit.IsEmpty && FindExit(image,Bar.Width/929.0)==Exit;
                if(Links.ContainsValue(target)) return true;
                if(target!=Back) return false;
                // Проверяем серое кольцо кнопки возврата непосредственно перед кликом.
                double radius=17.5*Bar.Width/930.0;
                int grey=0;
                for(int i=0;i<24;i++) {
                    double a=i*Math.PI/12;
                    int x=Back.X+(int)Math.Round(radius*Math.Cos(a));
                    int y=Back.Y+(int)Math.Round(radius*Math.Sin(a));
                    if(x<0 || y<0 || x>=image.Width || y>=image.Height) return false;
                    var c=image.GetPixel(x,y);
                    if(c.R>=85 && Math.Abs(c.B-c.R)<45) grey++;
                }
                return grey>=14;
            }

            // Первичная проверка ищет крестик или стрелку. При наведении
            // РР4 меняет цвет кнопки. Сравниваем неизменную часть заголовка
            // с кадром, на котором подтвердили номер и положение кнопки.
            public bool AfterHover(Bitmap before,Bitmap current,Point target,bool wheel) {
                if(before.Size!=current.Size || !Matches(before,target,wheel)) return false;
                if(Card==0 && (wheel || Branch==0 || target!=Back && target!=Exit))
                    return Matches(current,target,wheel);
                Rectangle header;
                if(Card!=0) {
                    double scale=Bar.Width/929.0;
                    header=new Rectangle(Close.X-(int)Math.Round(1170*scale),
                        Close.Y+(int)Math.Round(17*scale),(int)Math.Round(550*scale),(int)Math.Round(51*scale));
                } else {
                    int kind;
                    if(PassOverview.Banner(current,out kind)!=Bar || kind!=Branch) return false;
                    if(target==Exit) {
                        int h=Exit.Y;
                        header=new Rectangle(before.Width/2-5*h,0,10*h,2*h);
                    } else header=new Rectangle(Bar.X,Bar.Y,Bar.Width/3,Bar.Height/2);
                }
                if(!new Rectangle(Point.Empty,current.Size).Contains(header)) return false;
                int ink=0,changed=0;
                for(int y=header.Top;y<header.Bottom;y+=2) for(int x=header.Left;x<header.Right;x+=2) {
                    var a=before.GetPixel(x,y);
                    var b=current.GetPixel(x,y);
                    if(Math.Max(a.G,b.G)<130) continue;
                    ink++;
                    if(Math.Abs(a.G-b.G)>32 || Math.Abs(a.R-b.R)>32 || Math.Abs(a.B-b.B)>32) changed++;
                }
                return ink>=25 && changed*50<=ink;
            }
        }

        internal sealed class Move
        {
            public Point Target;
            public int Wheel;
            public Move(Point target,int wheel=0) { Target=target; Wheel=wheel; }
        }

        readonly HashSet<int> seen=new HashSet<int>();
        readonly Dictionary<int,int> completed=new Dictionary<int,int>();
        readonly HashSet<int> opened=new HashSet<int>();
        readonly Dictionary<int,int[]> goals=new Dictionary<int,int[]>();
        readonly List<string> missing=new List<string>();
        CardPages pages;
        public PassScan(string command="scan-pass") {
            foreach(var field in command.Split('\t').Skip(1)) {
                var values=field.Split(',');
                int track=values[0]=="extra"?1:values[0]=="base"?2:0;
                if(track==0 || values.Length!=(track==1?43:30)) continue;
                goals[track]=values.Select(v=>v.StartsWith("g")?-Math.Max(1,PassCard.Number(v.Substring(1))):PassCard.Number(v)).ToArray();
            }
        }

        // Состояние относится только к одной открытой карточке. После
        // прокрутки блок «Состояние» уходит за верхнюю границу, заголовок остаётся.
        sealed class CardPages
        {
            readonly int goal;
            readonly Dictionary<string,string[]> fish=new Dictionary<string,string[]>();
            readonly Dictionary<string,double> positions=new Dictionary<string,double>();
            string prefix,lastKey;
            int steps,stalled,expected,weight,top;
            bool returning;
            public CardPages(int goal) { this.goal=goal; }
            public bool Incomplete { get; private set; }
            public string Progress {
                get { return fish.Count+(expected>0?"/"+expected:""); }
            }

            void Add(string record,double y) {
                var cells=record.Split('|');
                if(cells.Length!=6 || cells[0].Length==0) return;
                string key=cells[0];
                if(goal<0) {
                    // Две рыбы одного вида и веса могут занимать разные строки.
                    // Сравниваем высоту относительно начала прокручиваемого списка.
                    string stem=key+"|"+cells[1]+"|";
                    int i=0;
                    key=stem+i;
                    while(positions.ContainsKey(key) && Math.Abs(positions[key]-y)>42) key=stem+(++i);
                    positions[key]=y;
                }
                string[] old;
                if(fish.TryGetValue(key,out old)) {
                    if(old[1]==cells[1]) for(int i=2;i<cells.Length;i++)
                        if(old[i].Length==0) old[i]=cells[i];
                } else fish.Add(key,cells);
            }

            public int Read(Page page,out string update) {
                update=null;
                if(page.Key==lastKey) stalled++; else stalled=0;
                lastKey=page.Key;
                steps++;
                if(prefix==null && goal<0 && page.EmptyWeight && page.Fish.Length==0) return 0;
                string[] records=page.Fish;
                if(page.Message!=null) {
                    var fields=page.Message.Split('\t');
                    string header=string.Join("\t",fields.Take(6));
                    if(prefix!=null && header!=prefix) { Incomplete=true; return 0; }
                    if(prefix==null) top=page.Thumb;
                    prefix=header;
                    expected=fields[3]=="steps"?PassCard.Number(fields[4]):fields[3]=="done"?goal:0;
                    weight=fields[3]=="grams"?PassCard.Number(fields[4]):goal<0?-goal:0;
                    if(records.Length==0) records=fields.Skip(6).ToArray();
                }
                if(prefix==null) {
                    if(page.Thumb>140 && stalled<2 && steps<12) return 4;
                    Incomplete=true;
                    return 0;
                }
                double offset=page.ThumbHeight==0?0:(page.Thumb-top)*(745.0-top)/page.ThumbHeight;
                for(int i=0;i<records.Length;i++)
                    Add(records[i],i<page.FishY.Count?page.FishY[i]+offset:0);
                // Сохраняем распознанное после каждого шага, в том числе
                // при прерывании. Для суммы веса берём только счётчик игры.
                var batch=fish.Count>64 ? records : fish.Values.Select(v=>string.Join("|",v)).ToArray();
                update=prefix+(batch.Length==0?"":"\t"+string.Join("\t",batch));
                if(expected>0 && fish.Count==expected) return 0;
                if(steps>=50 || stalled>=2) {
                    Incomplete=true;
                    return 0;
                }
                if(page.Thumb>=0 && !returning && !page.Bottom) return -2;
                bool shortfall=expected>0 && fish.Count<expected ||
                    weight>0 && fish.Values.Sum(v=>PassCard.Number(v[1]))<weight;
                if(shortfall && page.Thumb>140) {
                    // При пропуске строки на стыке идём обратно с меньшим шагом.
                    returning=true;
                    return 1;
                }
                Incomplete=shortfall || expected>0 && fish.Count!=expected;
                return 0;
            }
        }

        int detail,unread;
        Rectangle listBar;
        bool closingPass;
        public Page ReadPage(Bitmap image,Reader reader) {
            return Page.Read(image,reader,detail,branch,listBar,closingPass);
        }
        int branch,finished,repeats,actions,expected;
        bool toCalendar,fromTop,slow,mismatch;
        string previous;
        public bool Started { get { return actions>0; } }
        public bool Ended { get; private set; }
        public string Status { get; private set; }
        public string Confirmed { get; private set; }
        public string Step { get; private set; }
        public string WaitingFor {
            get { return closingPass ? "выход из пасса" : detail!=0 ? "карточка №"+detail :
                toCalendar ? "выбор ветки" : expected!=0 ? "открытие ветки" :
                branch==0 ? "пасс РР4" : "список заданий"; }
        }
        public int Count { get { return finished+seen.Count; } }

        public Move Stop(string reason) {
            Ended=true;
            if(Count==71 && finished!=0) {
                if(mismatch) reason+=" · есть расхождение отметок со счётом РР4";
                if(unread!=0) reason+=" · неполные карточки: "+string.Join(", ",missing);
            }
            Status=reason+" · проверено "+Count+"/71";
            return null;
        }

        public Move Advance(Page page) {
            Confirmed=null;
            if(Ended) return null;
            if(closingPass) {
                Step="проверка выхода";
                return Stop(page.Outside?"Обе ветки прочитаны · пасс закрыт":"Выход из пасса не подтверждён");
            }
            if(++actions>510) return Stop("Превышено время обхода");
            if(detail!=0) {
                if(page.Card!=detail || page.Branch!=branch) return Stop("Карточка задания изменилась");
                string update;
                int wheel=pages.Read(page,out update);
                Confirmed=update;
                // Точный счётчик карточки важнее дуги из списка, в том числе
                // при повторном появлении строки после прокрутки.
                if(update!=null && page.Message!=null) {
                    var fields=page.Message.Split('\t');
                    int[] targets;
                    if(fields[3]=="done") completed[detail]=page.Cost(detail);
                    else if(fields[3]=="steps" && goals.TryGetValue(branch,out targets) &&
                            PassCard.Number(fields[5])==targets[detail]) {
                        if(PassCard.Number(fields[4])==targets[detail]) completed[detail]=page.Cost(detail);
                        else completed.Remove(detail);
                    }
                }
                Status=(branch==1?"Экстра":"Обычные")+" №"+detail+" · рыб "+pages.Progress;
                if(wheel!=0) {
                    Step="прокрутка внутри №"+detail+" · "+pages.Progress;
                    return new Move(page.Scroll,wheel);
                }
                Step="закрытие №"+detail;
                if(pages.Incomplete) {
                    unread++;
                    missing.Add((branch==1?"Экстра":"Обычные")+" №"+detail+" ("+pages.Progress+")");
                }
                pages=null;
                detail=0;
                previous=null;
                repeats=0;
                return new Move(page.Close);
            }
            if(page.Branch==0) {
                if(branch!=0 || expected!=0) return Stop("Не удалось открыть ветку");
                expected=toCalendar ? (finished==42?2:1) : 2;
                toCalendar=false;
                Status=expected==2?"Открываю обычные задания":"Открываю «Экстра»";
                Step=Status;
                return new Move(expected==2?page.Base:page.Extra);
            }
            if(toCalendar || expected!=0 && expected!=page.Branch || branch!=0 && page.Branch!=branch)
                return Stop("Ветка изменилась");
            expected=0;
            branch=page.Branch;
            int first=page.Rows.Keys.First(),last=page.Rows.Keys.Last();
            if(page.Key==previous) repeats++; else repeats=0;
            previous=page.Key;
            if(repeats>=2) return Stop("Список не прокручивается");
            if(first==1) fromTop=true;
            if(!fromTop) {
                Status="Возвращаюсь к первому заданию";
                Step=Status;
                return new Move(page.Scroll,12);
            }
            foreach(var pair in page.Rows) {
                seen.Add(pair.Key);
                if(pair.Value==180 && !opened.Contains(pair.Key)) completed[pair.Key]=page.Cost(pair.Key);
            }
            Confirmed=page.Message;
            Status=(branch==1?"Экстра":"Обычные")+" · "+seen.Count+"/"+page.Total+" заданий";
            // Сканируем и начатые, и выполненные задания с уловом.
            foreach(var pair in page.Rows) {
                Point link;
                int[] targets;
                int goal=goals.TryGetValue(branch,out targets)?targets[pair.Key]:0;
                // У малого веса зелёная дуга может быть уже одного пикселя.
                if(pair.Value<=0 && goal>=0 || !page.Links.TryGetValue(pair.Key,out link) ||
                   !opened.Add(pair.Key)) continue;
                detail=pair.Key;
                pages=new CardPages(goal);
                Step="открытие №"+detail;
                listBar=page.Bar;
                Status+=" · читаю №"+detail;
                return new Move(link);
            }
            Step="прокрутка "+first+"–"+last;
            if(last<page.Total) return new Move(page.Scroll,slow || page.Rows.Count<5 ? -1 : -3);
            if(seen.Count<page.Total) {
                if(slow) return Stop("Не все номера распознаны");
                slow=true;
                fromTop=false;
                return new Move(page.Scroll,12);
            }
            mismatch|=completed.Values.Sum()!=page.Score;
            if(finished!=0) {
                Step="выход из пасса";
                if(page.Exit.IsEmpty) return Stop("Обе ветки прочитаны · кнопка выхода не найдена");
                listBar=page.Bar;
                closingPass=true;
                Status="Обе ветки прочитаны · закрываю пасс";
                return new Move(page.Exit);
            }
            finished=page.Total;
            seen.Clear();
            completed.Clear();
            opened.Clear();
            branch=0;
            previous=null;
            toCalendar=true;
            Step="возврат к календарям";
            fromTop=slow=false;
            return new Move(page.Back);
        }
    }
}
