using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Windows.Forms;
using System.Threading.Tasks;

namespace FishPointCatch
{
    internal sealed class RegionForm : Form
    {
        readonly Bitmap image;
        readonly Reader reader;
        readonly PictureBox canvas = new PictureBox();
        readonly Label message;
        readonly Button use, test, reset;
        Point anchor;
        bool busy;
        public RectangleF RegionBox;

        public RegionForm(Bitmap picture, RectangleF region, Reader ocr)
        {
            reader=ocr;
            image=picture;
            RegionBox=region;
            Text="FishPoint Catch   ·   Проверка распознавания";
            AutoScaleDimensions=new SizeF(96,96);
            AutoScaleMode=AutoScaleMode.Dpi;
            StartPosition=FormStartPosition.CenterParent;
            BackColor=CatchForm.Bg;
            ClientSize=new Size(868,560);
            MinimumSize=new Size(724,460);
            var prompt=CatchForm.Caption("Обведите название и вес вместе. Оставьте небольшой отступ вокруг текста.",11,CatchForm.White);
            prompt.SetBounds(18,9,832,35);
            prompt.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top;
            canvas.SetBounds(18,52,832,396);
            canvas.BackColor=Color.FromArgb(4,13,20);
            canvas.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top|AnchorStyles.Bottom;
            canvas.Cursor=Cursors.Cross;
            canvas.Paint+=PaintCanvas;
            canvas.Resize+=delegate { canvas.Invalidate(); };
            canvas.MouseDown+=delegate(object s,MouseEventArgs e) {
                if(!busy && Frame.Contains(e.Location) && e.Button==MouseButtons.Left) {
                    anchor=e.Location;
                    canvas.Capture=true;
                    dragging=true;
                }
            };
            canvas.MouseMove+=delegate(object s,MouseEventArgs e) { if(dragging) SelectBox(e.Location); };
            canvas.MouseUp+=delegate(object s,MouseEventArgs e) {
                if(!dragging) return;
                dragging=false;
                canvas.Capture=false;
                SelectBox(e.Location);
                if(RegionBox.Width*image.Width<24 || RegionBox.Height*image.Height<16) RegionBox=RectangleF.Empty;
                ShowChoice();
            };
            message=CatchForm.Caption("",11,CatchForm.Mint);
            message.SetBounds(18,454,832,35);
            message.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Bottom;
            test=CatchForm.ButtonOf("Проверить",144);
            reset=CatchForm.ButtonOf("Всё окно",132);
            use=CatchForm.ButtonOf("Применить к игре",193,true);
            test.Location=new Point(18,500); reset.Location=new Point(172,500); use.Location=new Point(657,500);
            test.Anchor=reset.Anchor=AnchorStyles.Left|AnchorStyles.Bottom;
            use.Anchor=AnchorStyles.Right|AnchorStyles.Bottom;
            reset.Click+=delegate { RegionBox=RectangleF.Empty; ShowChoice(); };
            use.Click+=delegate { DialogResult=DialogResult.OK; };
            test.Click+=async delegate { await Preview(); };
            Controls.AddRange(new Control[]{canvas,prompt,message,test,reset,use});
            FormClosing+=delegate(object s,FormClosingEventArgs e) { e.Cancel=busy; };
            ShowChoice();
        }
        bool dragging;
        Rectangle Frame {
            get {
                double k=Math.Min((double)canvas.Width/image.Width,(double)canvas.Height/image.Height);
                var w=(int)(image.Width*k); var h=(int)(image.Height*k);
                return new Rectangle((canvas.Width-w)/2,(canvas.Height-h)/2,w,h);
            }
        }
        void ShowChoice()
        {
            canvas.Invalidate();
            message.Text=RegionBox.IsEmpty ? "Всё окно. Проверка снимка не добавит строку в CSV." : "Область выбрана. Проверьте её перед применением.";
        }
        void SelectBox(Point p)
        {
            var box=Frame;
            int x=Math.Max(box.Left,Math.Min(box.Right,p.X)),y=Math.Max(box.Top,Math.Min(box.Bottom,p.Y));
            RegionBox=new RectangleF((float)(Math.Min(x,anchor.X)-box.Left)/box.Width,(float)(Math.Min(y,anchor.Y)-box.Top)/box.Height,
                (float)Math.Abs(x-anchor.X)/box.Width,(float)Math.Abs(y-anchor.Y)/box.Height);
            canvas.Invalidate();
        }
        void PaintCanvas(object sender,PaintEventArgs e)
        {
            var box=Frame;
            e.Graphics.DrawImage(image,box);
            if(RegionBox.IsEmpty) return;
            var rect=ScreenGrab.Area(RegionBox,box.Size);
            rect.Offset(box.Location);
            using(var shade=new SolidBrush(Color.FromArgb(155,0,8,16)))
            using(var border=new Pen(CatchForm.Mint,2)) {
                e.Graphics.ExcludeClip(rect);
                e.Graphics.FillRectangle(shade,box);
                e.Graphics.ResetClip();
                e.Graphics.DrawRectangle(border,rect);
            }
        }
        async Task Preview()
        {
            var r=ScreenGrab.Area(RegionBox,image.Size);
            if(r.Width<12 || r.Height<8) return;
            busy=true;
            test.Enabled=use.Enabled=reset.Enabled=false;
            message.Text="Распознаю…";
            try {
                using(var copy=image.Clone(r,PixelFormat.Format32bppArgb)) {
                    Result match=await Task.Run(()=>reader.Recognize(copy,false) ?? reader.Recognize(copy,true) ?? reader.Recognize(copy,true,true));
                    message.Text=match==null?"Пара не найдена. Выделите только одну рыбу и её вес.":match.Caption+"    ·    Тест без записи";
                }
            } catch(Exception ex) { message.Text="Ошибка OCR. "+ex.Message; }
            finally { busy=false; test.Enabled=use.Enabled=reset.Enabled=true; }
        }
    }
}
