import type { Source } from './types';

export const sourceLabels: Record<Source, {
  badge: string; name: string; title: string; detail: string; footer: string; chatWelcome: string; hiddenDetail: string;
}> = {
  demo: {
    badge: 'ÖRNEK VERİ', name: 'Kurgusal örnek kadro', title: 'Örnek kadroyla özgürce keşfet.',
    detail: 'Oyun gerektirmez. Oyuncular ve özellikleri kurgusaldır.', footer: 'Kurgusal örnek veri',
    chatWelcome: 'Kurgusal kadronun güçlü yanlarını keşfet. Oyun sahibi olman gerekmiyor.',
    hiddenDetail: 'Bu kadrodaki değerler kurgusaldır.',
  },
  manual: {
    badge: 'MANUEL VERİ', name: 'Manuel içe aktarılan kadro', title: 'Manuel kadroyla çalışıyorsun.',
    detail: 'Veriler seçtiğin dosyadan alındı.', footer: 'Manuel içe aktarma',
    chatWelcome: 'İçe aktardığın kadroyu, rol uyumunu ve diziliş seçeneklerini birlikte değerlendir.',
    hiddenDetail: 'Yalnızca dosyada bulunan değerler gösterilir.',
  },
  live: {
    badge: 'FM27 VERİSİ', name: 'FM27’den alınan son kadro', title: 'FM27 kadron çalışma alanında.',
    detail: 'Kadro, son alımın yapıldığı oyun durumunu gösterir.', footer: 'FM27’den alınan kadro',
    chatWelcome: 'FM27’den alınan son kadroyu, rol uyumunu ve diziliş seçeneklerini birlikte değerlendir.',
    hiddenDetail: 'Yalnızca oyundan alınan değerler gösterilir.',
  },
};

export const captureTimeText = (date: string) => new Date(date).toLocaleString('tr-TR');
