set -e
pin=87416418657359cb625c412a48b6e1d6d41c29bd
for lg in hin chi_sim jpn ara tha ben tel kan sin mar kor chi_tra rus heb fra deu spa tam tur vie pol ell; do
 f="$lg.traineddata"
 if [ ! -s "$f" ];then curl -fsSL --retry 1 --max-time 35 "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$pin/$f" -o "$f" || continue; fi
 sha256sum "$f"
done
