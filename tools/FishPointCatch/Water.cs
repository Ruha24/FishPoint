using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Keep only an exact catalogue key. No screenshot or OCR text is retained.
    internal sealed class WaterTracker
    {
        static readonly Dictionary<string,string> names = new Dictionary<string,string> {
            {"strafnoi_prud","Штрафной пруд"}, {"vyunok","Вьюнок"}, {"komarinoe","Комариное"},
            {"losinoe","Лосиное"}, {"belaya","Белая"}, {"old_burg","Старый Острог"},
            {"kuori","Куори"}, {"bear","Медвежье"}, {"volkhov","Волхов"},
            {"donets","Северский Донец"}, {"sura","Сура"}, {"ladoga","Ладожское озеро"},
            {"amber","Янтарное"}, {"archipelago","Ладожский Архипелаг"}, {"ahtuba","Ахтуба"},
            {"copper","Медное"}, {"tunguska","Нижняя Тунгуска"}, {"yama","Яма"},
            {"norway","Норвежское море"}
        };
        static readonly Dictionary<string,string> aliases = Aliases();
        static Dictionary<string,string> Aliases() {
            var result=new Dictionary<string,string>();
            foreach(var pair in names) result.Add(Clean(pair.Value),pair.Key);
            result["ладожское"]="ladoga";
            result["н тунгуска"]="tunguska";
            result["с донец"]="donets";
            foreach(var slug in new[]{"komarinoe","losinoe","old_burg","kuori","bear","amber","copper"})
                result[Clean(names[slug])+" озеро"]=slug;
            return result;
        }
        static string Clean(string text) {
            var b=new StringBuilder();
            const string latin="abcehkmoptxy", russian="авсенкмортху";
            foreach(char c in text.ToLowerInvariant().Replace('ё','е')) {
                int i=latin.IndexOf(c);
                if(i>=0) b.Append(russian[i]);
                else if(char.IsLetterOrDigit(c)) b.Append(c);
                else if(b.Length>0 && b[b.Length-1]!=' ') b.Append(' ');
            }
            return b.ToString().TrimEnd();
        }
        static readonly Regex excluded=new Regex(
            @"^(?:выбор водоема|выберите водоем|список водоемов|карта мира|путешествия|перейти на водоем|переехать|отправиться|переместиться|стоимость поездки|стоимость переезда|поехать|рекорды|рейтинг|соревнования|задания|магазин|садок|чат|водоемы)( |$)");
        static readonly Regex locationPrefix=new Regex(
            @"^(?:(?:текущий|ваш) водоем|текущая локация|место ловли|вы находитесь(?: на водоеме)?|вы прибыли(?: на водоем)?|добро пожаловать на водоем|загрузка(?: водоема| локации)?) ");
        static readonly Regex kind=new Regex(@"^(?:р|река|оз|озеро|пруд) ");
        static readonly Regex loading=new Regex(@"^загрузка(?: водоема| локации| мира| игры| сцены)?(?: \d{1,3})?$");

        internal static string Name(string slug) {
            string value;
            return names.TryGetValue(slug,out value) ? value : "";
        }
        internal static string Named(string label) {
            string slug;
            return aliases.TryGetValue(kind.Replace(Clean(label),""),out slug) ? slug : "";
        }
        internal static string Detect(List<Row> rows,int width,int height,bool arriving,bool known=false) {
            if(PassCard.Visible(rows)) return "";
            string found="";
            bool identified=false, load=false, title=false;
            foreach(var row in rows) {
                string text=Clean(row.Text);
                if(excluded.IsMatch(text)) return "";
                if(loading.IsMatch(text)) { load=true; continue; }
                bool explicitLocation=locationPrefix.IsMatch(text);
                string place=locationPrefix.Replace(text,"");
                bool typed=kind.IsMatch(place);
                string slug;
                if(!aliases.TryGetValue(kind.Replace(place,""),out slug)) continue;
                if(found!="" && found!=slug) return "";
                found=slug;
                // A short common noun alone is not a location.
                if(slug=="yama" && !typed && !explicitLocation && !load) continue;
                bool prominent=row.H>=height*.022 && Math.Abs(row.X+row.W/2-width/2)<width*.30;
                bool header=row.Y<height*.16 && row.H>=height*.012;
                identified |= explicitLocation || (!known && typed && (header || prominent));
                title |= prominent && arriving;
            }
            return identified || title || load ? found : "";
        }

        readonly WaterMemory memory;
        WaterSignature current;
        string candidate="", detected="", fromLog="", manual, added="", confirmed="";
        string notice="";
        int visit;
        public WaterTracker(string folder=null) { memory=new WaterMemory(folder); }
        public string Learned { get { return memory.Slugs; } }
        public string Ticket { get { return current==null || memory.Error!="" ? "" : visit.ToString(); } }
        public string Notice { get { return memory.Error!="" ? memory.Error : notice; } }
        DateTime last, until;
        public bool LogOnly { get; private set; }
        public bool ReadScreen { get { return Auto && !LogOnly && fromLog==""; } }
        public string Slug { get { return manual??(fromLog!="" ? fromLog : detected); } }
        public bool Auto { get { return manual==null; } }
        public bool Arriving { get { return DateTime.UtcNow<until; } }
        public string Source { get { return Slug=="" ? "" : !Auto || confirmed!="" ? "Вручную" :
            fromLog!="" ? (memory.Votes>=3 ? "Общая база · "+memory.Votes : "Player.log (по признакам)") : "Экран РР4 (OCR)"; } }
        void ClearScreen() {
            detected=candidate="";
            until=DateTime.UtcNow.AddSeconds(35);
        }
        public void Reset(WaterSignature scene=null) {
            visit++;
            current=scene;
            confirmed=added="";
            Resolve();
            ClearScreen();
        }
        void Resolve() {
            bool ambiguous;
            fromLog=memory.Identify(current,out ambiguous);
            notice=ambiguous ? "По журналу подходят несколько водоёмов. Выберите текущий вручную." : memory.Hint;
        }
        public void RefreshShared() {
            memory.RefreshShared();
            if(confirmed=="") Resolve();
        }
        public void Learn(string ticket,string slug) {
            if(!Auto || Ticket=="" || Ticket!=ticket || WaterTracker.Name(slug)=="") {
                notice="Водоём не запомнен. Дождитесь загрузки и выберите его заново.";
                return;
            }
            try {
                added=memory.Update(slug,current,added);
                bool ambiguous;
                memory.Identify(current,out ambiguous);
                notice="Запомнен водоём «"+Name(slug)+"»."+(ambiguous ?
                    " Есть похожие записи. При следующем совпадении потребуется выбор." : "");
            } catch(IOException) { notice="Не удалось записать waters-v1.tsv. Выбор действует до переезда."; }
              catch(UnauthorizedAccessException) { notice="Нет доступа к waters-v1.tsv. Выбор действует до переезда."; }
            confirmed=fromLog=slug;
            ClearScreen();
        }
        public void Forget(string slug) {
            try {
                memory.Update(slug,null,"");
                if(confirmed==slug) confirmed=added="";
                if(confirmed=="") Resolve();
                notice="Удалены сохранённые примеры для «"+Name(slug)+"». "+notice;
            } catch(IOException) { notice="Не удалось удалить примеры из waters-v1.tsv."; }
              catch(UnauthorizedAccessException) { notice="Нет доступа к waters-v1.tsv."; }
        }
        public void SetLogOnly(bool enabled) {
            LogOnly=enabled;
            ClearScreen();
        }
        public void Choose(string value) {
            if(value!=null && value!="" && !names.ContainsKey(value)) return;
            manual=value;
            ClearScreen();
        }
        public bool Observe(string slug,DateTime now) {
            if(!ReadScreen || slug=="" || slug==detected) { candidate=""; return false; }
            if(candidate==slug && (now-last).TotalSeconds<=3) {
                detected=slug;
                candidate="";
                until=DateTime.MinValue;
                return true;
            }
            candidate=slug;
            last=now;
            return false;
        }
        public bool Pending { get { return candidate!=""; } }
    }
}
