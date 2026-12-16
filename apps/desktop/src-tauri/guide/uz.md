# WALL-E foydalanuvchi qo'llanmasi (o'zbekcha)

<!-- Yordamchi chat ishlatadi (ADR-0043). Har bir mavzu "## <id>: <sarlavha>"
qatori bilan boshlanadi. Bo'limlar qisqa bo'lsin, ilovadagi tugma va sahifa
nomlari aynan yozilsin. Bu yerda yozilgan har bir buyruq mavjud bo'lishi shart. -->

## start: Boshlash
WALL-E kompyuteringizda ishlaydi va Telegram xabarlari, vazifalar va AI javoblarida yordam beradi. Birinchi qadamlar:
1. "Akkauntlar" sahifasi: "Telegram'ni ulash" tugmasini bosing va kiring.
2. "AI modellari" sahifasi: "AI ulanish qo'shish" ni bosib kalit qo'shing (bepul kalitlar bor, masalan Groq yoki Google Gemini).
3. "Chatlar" sahifasi: chatni oching va "Bu chatda AI" ni tanlang: O'chiq, Taklif yoki Avto.
4. "Yordamchi" sahifasi: nima kerakligini oddiy so'z bilan yozing yoki buyruqlar uchun / yozing.
/holat hozir nima ishlayotganini ko'rsatadi; /yordam barcha buyruqlar ro'yxati.

## telegram: Telegram akkauntlarini ulash
1. "Akkauntlar" sahifasini oching va "Telegram'ni ulash" ni bosing.
2. "QR kodni skanerlash" (tavsiya etiladi): telefonda Telegram → Sozlamalar → Qurilmalar → "Link Desktop Device" (kompyuterni ulash) ni oching va kodni skanerlang.
3. Yoki "Telefon raqami": mamlakat kodini tanlang, raqamni kiriting, Telegram yuborgan kodni yozib "Kodni tasdiqlash" ni bosing. Ikki bosqichli tekshiruv bo'lsa, parolni kiritib "Parolni tasdiqlash" ni bosing.
4. Yana bir akkaunt: "Telegram akkauntlari" bo'limida "Yangi akkaunt nomi" ga nom yozing, "Akkaunt qo'shish" ni bosing va xuddi shunday ulang.
Akkaunt yonidagi "O'chirish" uni WALL-E'dan chiqaradi. Kod va parollar faqat shu himoyalangan formada yoziladi, Yordamchi chatiga hech qachon yozilmaydi.

## max: MAX botni ulash
MAX rasmiy Bot API orqali ishlaydi, shuning uchun WALL-E shaxsiy akkauntni emas, botni ulaydi.
1. MAX'da bot yarating va uning tokenini nusxalang.
2. "Akkauntlar" → "MAX Bot API": "Akkaunt identifikatori" (istalgan nom, masalan max-default) va "Bot tokeni" ni kiriting.
3. "Saqlash va tekshirish" ni bosing. Token tizim kalitlar omboriga yoziladi va boshqa ko'rsatilmaydi.
"Saqlangan ma'lumotni o'chirish" botni uzadi. Viber "Akkauntlar" sahifasida ko'rinadi, lekin bu versiyada mavjud emas.

## chats: Xabarlarni o'qish va yuborish
1. "Chatlar" ni oching. Yuqorida akkauntni (dumaloq harflar), chapda chatni tanlang; "Chatlarni qidirish" nom bo'yicha topadi.
2. Pastdagi maydonga yozing va "Yuborish" ni bosing. Aniq bir xabarga javob uchun undagi "Javob berish" ni bosing.
3. Rasmlar bosilganda ochiladi, ovozli xabarlar joyida eshitiladi, hujjatlar "Hujjatni saqlash" bilan saqlanadi.
Yordamchidan ham bitta xabar yuborish mumkin: oddiy so'z bilan ayting ("Azizga uchrashuv 15:00 ga ko'chganini yozib yubor"; matnni yordamchi yozadi) yoki aniq matnni /yubor @ism "matn" bilan yozing. Matn avval sizga ko'rsatiladi; tasdiqlagach 10 soniya "Bekor qilish" imkoni bilan turadi va darhol yuboriladi.

## chat_ai: Chatdagi AI (O'chiq, Taklif, Avto)
Har bir chatda "Bu chatda AI" bor:
- O'chiq: AI bu chatda hech narsa qilmaydi.
- Taklif: "AI javobini taklif qilish" ni bosing; AI oxirgi 30 xabarni o'qib qoralama ko'rsatadi, uni "Tahrirlash", "Yuborish" yoki "Rad etish" mumkin.
- Avto: AI jimlikdan keyin siz nomingizdan javob beradi. Buning uchun "AI modellari" sahifasida "\"Avto\" rejimdagi chatlarga avtomatik javob berish" yoqilgan va avtomatlashtirish to'xtatilmagan bo'lishi kerak.
Guruhlarda Avto faqat siz egasi yoki admini bo'lgan guruhlarda va faqat sizni eslagan yoki sizga javob bergan xabarlar uchun ishlaydi.
Yordamchidan: /avto <chat> off|taklif|avto, masalan /avto Aziz taklif.

## ai_connections: AI ulanishlari va kalitlar
1. "AI modellari" → "AI ulanish qo'shish" → "Provayderni tanlang".
2. "API kalit" ni qo'ying (u tizim kalitlar omboriga yoziladi), "Modellarni yuklash" ni bosing, modelni tanlab saqlang.
3. Tekshirish uchun "Tekshirish" ni bosing. "Yuqoriga"/"Pastga" tartibni o'zgartiradi; "Parallel so'rovlar" bitta kalit bir vaqtda nechta so'rovga javob berishini belgilaydi (bepul kalitlarda 1 qoldiring).
Yoqilgan ulanishlar birga ishlaydi; biri chegaraga yetsa, keyingisi javob beradi.
Kalitlar faqat shu formada kiritiladi, chatga emas. Yordamchidan: /ai (ro'yxat), /ai test <nom>, /ai on|off <nom>, /ai up|down <nom>, /ai capacity <nom> <1-8>.

## auto_replies: Siz nomingizdan avtomatik javoblar
"AI modellari" sahifasida, "Shaffoflik" va "Men nomimdan avtomatik javob" bo'limlarida:
1. "AI'ga men tanlagan chatlar xabarlarini o'qishga ruxsat berish" ni yoqing (asosiy kalit).
2. "\"Avto\" rejimdagi chatlarga avtomatik javob berish" ni yoqing.
3. "Javobdan oldin kutish (soniya)": oxirgi xabardan keyin shuncha kutadi; o'zingiz javob bersangiz, AI jim turadi.
4. Ixtiyoriy: "Rejimi tanlanmagan barcha shaxsiy chatlarda ham javob berish", "WALL-E:" belgisi va "AI uchun qo'shimcha ko'rsatmalar" (qanday yozishingiz; "Ko'rsatmalarni saqlash" ni bosing).
Har bir avtomatik javob yuqoridagi qo'ng'iroqcha ostida ko'rinadi. Yordamchidan: /avto javoblar on|off, /avto hammaga on|off, /sozlamalar kechikish <soniya>, /sozlamalar belgi on|off.
AI javob bermasa: chat "Avto" rejimida, yuqoridagi ikkala kalit yoqilgan, avtomatlashtirish to'xtatilmagan (/holat ko'rsatadi) va AI ulanishi ishlayotgan bo'lishi kerak ("AI modellari" sahifasida "Tekshirish"). Guruhlarda AI faqat sizni eslagan yoki sizga javob bergan xabarlarga javob beradi.

## decisions: Qaror kerak bo'lganda sizdan so'rash
Kimdir faqat siz hal qiladigan narsani so'rasa (uchrashuv, pul, va'da), AI taxmin qilish o'rniga avval sizdan so'raydi.
1. "AI modellari" → "Qaror kerak bo'lsa mendan so'ra".
2. Qayerga so'rashini belgilang: me (Saqlangan xabarlaringiz) yoki boshqa @username'ingiz.
3. Ixtiyoriy: kutish paytida odamga yuboriladigan xabar va qachon eslatish.
Telegram'da variant raqami bilan javob berasiz (yoki savolga reply qilasiz); AI odamga qaroringizga mos javob yozadi.

## knowledge: Javoblar ro'yxati va "Men haqimda"
Ikkalasi faqat avtomatik javoblarda ishlatiladi.
- "Javoblar ro'yxati" ("AI modellari" sahifasi): tez-tez beriladigan savollarga standart javoblaringiz (narx, manzil, ish vaqti). AI ulardagi faktlarni aynan saqlaydi. Yordamchidan: /javoblar, /javoblar add savol = javob, /javoblar remove <raqam>.
- "Men haqimda": siz haqingizda uzunroq matn (nima ish qilasiz, qanday bog'lanish mumkin), 8000 belgigacha. Parol yoki shaxsiy ma'lumot yozmang: u har bir avtomatik javob bilan AI provayderiga yuboriladi.

## notes: Odamlar haqida eslatma va qisqa nomlar
Eslatma AI'ga odam kimligini va u bilan qanday gaplashishni aytadi (masalan: sinfdosh, "sen" deb gaplashamiz, futbolni yaxshi ko'radi).
1. "Chatlar": chatni oching, "Bu odam haqida (AI uchun)" ga yozing va "Eslatmani saqlash" ni bosing. "AI bilan qoralama" tarixdan eslatma taklif qiladi.
2. Yoki Yordamchida: /eslatma Aziz (ko'rish), /eslatma Aziz + matn (qo'shish), /eslatma Aziz = matn (almashtirish), /eslatma Aziz - (o'chirish), /eslatma Aziz qoralama.
Qisqa nomlar: /taxallus boss = @Sardor, keyin ism o'rniga "boss" deb yozasiz. Eslatmalar shifrlangan bazada turadi va faqat o'sha odamga javob yozilganda AI'ga yuboriladi.

## tasks: Rejali vazifalar
"Vazifalar" sahifasida uchta bo'lim bor: vazifalar ro'yxati, "Topshiriqlar" va "Suhbat topshiriqlari".
1. Eng osoni: Yordamchiga nima va qachon bo'lishini yozing, masalan: "har ish kuni 9:00 da savdo guruhiga hisobot yuborishni eslat". Forma to'ladi; "Yakuniy hisobot" ni tekshirib "Yaratish" ni bosing.
2. Yoki "Vazifalar" sahifasida "Vazifa yaratish": "Amal" ni (desktop bildirishnoma, topshiriq va eslatmalar, odam bilan suhbat), "Jadval" ni (bir martalik, har kuni, har hafta, takroriy interval) tanlab saqlang.
Yordamchidan: /vazifa <tavsif>, /vazifalar (ro'yxat), /vazifalar on|off|run|delete <raqam yoki nom>, /hisobot (natijalar). "Ish oqimlari" sahifasi hali tayyor emas.

## check_ins: Topshiriq va eslatmalar
Topshiriq odamlarga ish yuboradi, keyin kim javob berganini tekshiradi, faqat javob bermaganlarga eslatadi va sizga hisobot beradi.
- "Kimga yuboriladi": guruh (odamlar eslatilgan bitta post; siz guruh egasi yoki admini bo'lishingiz kerak) yoki har bir odamga alohida. "Owner, admin va botlardan tashqari hammasi" butun guruhni tanlaydi.
- Maydonlar: ish, "Aniq xabar (ixtiyoriy)", "Tekshirish (daqiqadan keyin)", "Eslatmalar" (0-3), "Eslatmalar orasi (daqiqa)", "Hisobot (soatdan keyin)".
Natijalar "Vazifalar" → "Topshiriqlar" da: "Hozir eslatish", "Yopish va hisobot", "O'chirish". Yordamchi uchun misol: /vazifa har kuni 9:00 da dizayn guruhidan bajarilgan ishni so'ra.

## conversations: Bitta odam bilan suhbat (AI)
AI bitta odamga mavzungiz bo'yicha yozadi, uning javoblariga javob beradi va natijani aytadi.
- Maydonlar: odam (shaxsiy chat), "Mavzu va maqsad", "Birinchi xabar (ixtiyoriy)", "AI xabarlari (ko'pi bilan)" (1-30), "Tugash muddati (soat)", "Javob bo'lmasa eslatma (soat, 0 = yo'q)".
- Odam faqat siz javob bera oladigan narsani so'rasa, topshiriq sizni kutadi: Telegram'da o'zingiz javob bering, keyin "Davom ettirish" ni bosing.
Ular "Vazifalar" → "Suhbat topshiriqlari" da. Yordamchidan: /suhbat Azizdan sayt dizayni qachon tayyor bo'lishini so'ra.

## assistant: Yordamchi chatidan foydalanish
- Oddiy so'z bilan yozing; yordamchi savollarga javob beradi va vazifa formalarini to'ldiradi. Siz tasdiqlamaguningizcha hech narsa yaratilmaydi va yuborilmaydi.
- Buyruqlar / bilan boshlanadi: / yozsangiz ro'yxat ochiladi. @ yozsangiz odam tanlash ro'yxati ochiladi.
- Ro'yxatdan vazifalar yaratish uchun "Excel yoki Word fayl biriktirish"; "Shablonni yuklab olish" Excel ko'rinishini beradi.
- "Tarix" so'nggi 30 kunda chatdan bajarilgan buyruqlarni ko'rsatadi.
- Tugmalar birikmasi (masalan Ctrl+Space) Yordamchini istalgan dasturdan ochadi: "Sozlamalar" sahifasida yoki /sozlamalar tugma Ctrl+Space bilan o'rnating.
- AI ulanmagan bo'lsa ham buyruqlar ishlaydi.

## safety: Pauza va favqulodda to'xtatish
- /pauza yangi avtomatik javoblar va vazifalarni to'xtatib turadi; /davom davom ettiradi. Ikkalasi "Avtomatlashtirish" sahifasida ham bor.
- /toxtat favqulodda to'xtatish: AI band bo'lsa ham barcha yangi avtomatlashtirishni darhol to'sadi. "Sozlamalar" sahifasida "Favqulodda to'xtatishni bekor qilish" ni bosmaguningizcha yoqilgan qoladi.
- Tray belgisi menyusida ham "Pause automation", "Resume automation", "Emergency stop" va "Open Assistant" bor.

## settings: Sozlamalar va ko'rinish
"Sozlamalar" sahifasi:
- "Mavzu" va "Interfeys tili".
- "Tizimga kirganimda ishga tushirish", "Oynani yopganda trayga yashirish" (fonda ishlashda davom etadi), "Holat bildirishnomalarini ko'rsatish".
- "Yordamchini ochish tugmasi".
- "Favqulodda boshqaruv": favqulodda to'xtatishni bekor qilish.
Yordamchidan: /sozlamalar (ko'rish), /sozlamalar mavzu dark|light|mint, /sozlamalar til uz|ru|en, /sozlamalar avtostart on|off, /sozlamalar tray on|off, /sozlamalar bildirishnoma on|off.

## status: Holat, faollik va tarix
- /holat: avtomatlashtirish holati, AI ulanishlari (band yoki dam olmoqda), ochiq topshiriqlar va kim javob bermagani.
- "Umumiy ko'rinish": akkauntlar va vazifalar xulosasi.
- "Faollik": runtime holati va hodisalar tarixi.
- Yordamchi → "Tarix": chatdan bajarilgan buyruqlar.
- Yuqoridagi qo'ng'iroqcha avtomatik javoblar va bildirishnomalarni ko'rsatadi.

## privacy: Ma'lumotlaringiz qayerga boradi
- Hammasi kompyuteringizda ishlaydi; WALL-E serveri yo'q.
- Telegram seanslari, kalitlar va tokenlar tizim kalitlar omborida; xabarlar va eslatmalar shifrlangan bazada.
- Matn AI provayderingizga faqat siz ruxsat berganda boradi: Taklif yoki Avto rejimidagi chatlar, javoblar ro'yxati, "Men haqimda" va eslatmalar (avtomatik javoblar bilan) hamda Yordamchiga yozganlaringiz.
- Yordamchi chatiga parol, kod yoki API kalit yozmang; WALL-E kalitga o'xshagan matnni to'sib qo'yadi.
