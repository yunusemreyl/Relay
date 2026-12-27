use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Tr = 1,
    De = 2,
    Fr = 3,
    Es = 4,
    It = 5,
    Pt = 6,
    Ru = 7,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn detect_system_lang() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let lower = val.trim().to_ascii_lowercase();
            if lower.is_empty() || lower == "c" || lower == "posix" {
                continue;
            }
            if lower.starts_with("tr") {
                return Lang::Tr;
            }
            if lower.starts_with("de") {
                return Lang::De;
            }
            if lower.starts_with("fr") {
                return Lang::Fr;
            }
            if lower.starts_with("es") {
                return Lang::Es;
            }
            if lower.starts_with("it") {
                return Lang::It;
            }
            if lower.starts_with("pt") {
                return Lang::Pt;
            }
            if lower.starts_with("ru") {
                return Lang::Ru;
            }
            return Lang::En;
        }
    }
    Lang::En
}

pub fn set_language(code: &str) {
    let lang = match code.trim().to_ascii_lowercase().as_str() {
        "en" => Lang::En,
        "tr" => Lang::Tr,
        "de" => Lang::De,
        "fr" => Lang::Fr,
        "es" => Lang::Es,
        "it" => Lang::It,
        "pt" => Lang::Pt,
        "ru" => Lang::Ru,
        _ => detect_system_lang(),
    };
    CURRENT_LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn current_lang() -> Lang {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Lang::Tr,
        2 => Lang::De,
        3 => Lang::Fr,
        4 => Lang::Es,
        5 => Lang::It,
        6 => Lang::Pt,
        7 => Lang::Ru,
        _ => Lang::En,
    }
}

#[inline]
pub fn tr<'a>(en: &'a str, tr_text: &'a str) -> &'a str {
    match current_lang() {
        Lang::En => en,
        Lang::Tr => tr_text,
        other => translate_extra(en, other).unwrap_or(en),
    }
}

fn translate_extra(en: &str, lang: Lang) -> Option<&'static str> {
    let idx = match lang {
        Lang::De => 0,
        Lang::Fr => 1,
        Lang::Es => 2,
        Lang::It => 3,
        Lang::Pt => 4,
        Lang::Ru => 5,
        _ => return None,
    };

    // [De, Fr, Es, It, Pt, Ru]
    let row: [&'static str; 6] = match en {
        "Relay Preferences" => [
            "Relay-Einstellungen",
            "Préférences de Relay",
            "Preferencias de Relay",
            "Preferenze di Relay",
            "Preferências do Relay",
            "Настройки Relay",
        ],
        "Device & Identity" => [
            "Gerät & Identität",
            "Appareil et identité",
            "Dispositivo e identidad",
            "Dispositivo e identità",
            "Dispositivo e identidade",
            "Устройство и имя",
        ],
        "Device Name" => [
            "Gerätename",
            "Nom de l'appareil",
            "Nombre del dispositivo",
            "Nome dispositivo",
            "Nome do dispositivo",
            "Имя устройства",
        ],
        "Download Folder" => [
            "Download-Ordner",
            "Dossier de téléchargement",
            "Carpeta de descargas",
            "Cartella di download",
            "Pasta de transferências",
            "Папка загрузок",
        ],
        "Keep Running in Background" => [
            "Im Hintergrund weiterlaufen",
            "Exécuter en arrière-plan",
            "Seguir ejecutándose en segundo plano",
            "Mantieni in esecuzione in background",
            "Manter em execução em segundo plano",
            "Работать в фоновом режиме",
        ],
        "Keep listening for incoming transfers when the window is closed" => [
            "Weiter auf eingehende Übertragungen warten, wenn das Fenster geschlossen ist",
            "Continuer à écouter les transferts entrants lorsque la fenêtre est fermée",
            "Seguir escuchando transferencias entrantes al cerrar la ventana",
            "Continua ad ascoltare i trasferimenti in arrivo alla chiusura della finestra",
            "Continuar a aguardar transferências ao fechar a janela",
            "Продолжать принимать файлы при закрытом окне",
        ],
        "Auto (System)" => [
            "Automatisch (System)",
            "Automatique (Système)",
            "Automático (Sistema)",
            "Automatico (Sistema)",
            "Automático (Sistema)",
            "Авто (Система)",
        ],
        "Language / Dil" => [
            "Sprache / Language",
            "Langue / Language",
            "Idioma / Language",
            "Lingua / Language",
            "Idioma / Language",
            "Язык / Language",
        ],
        "Takes full effect after reopening Relay" => [
            "Wird nach einem Neustart von Relay vollständig wirksam",
            "Prend pleinement effet après le redémarrage de Relay",
            "Surte efecto completo tras reiniciar Relay",
            "Ha effetto completo dopo il riavvio di Relay",
            "Entra em vigor após reiniciar o Relay",
            "Полностью вступит в силу после перезапуска Relay",
        ],
        "Network & Speed" => [
            "Netzwerk & Geschwindigkeit",
            "Réseau et vitesse",
            "Red y velocidad",
            "Rete e velocità",
            "Rede e velocidade",
            "Сеть и скорость",
        ],
        "Prefer Wi-Fi Direct / Hotspot" => [
            "Wi-Fi Direct / Hotspot bevorzugen",
            "Préférer Wi-Fi Direct / Point d'accès",
            "Preferir Wi-Fi Direct / Punto de acceso",
            "Preferisci Wi-Fi Direct / Hotspot",
            "Preferir Wi-Fi Direct / Hotspot",
            "Предпочитать Wi-Fi Direct / Точку доступа",
        ],
        "Use Static TCP Port" => [
            "Statischen TCP-Port verwenden",
            "Utiliser un port TCP statique",
            "Usar puerto TCP estático",
            "Usa porta TCP statica",
            "Usar porta TCP estática",
            "Использовать статический порт TCP",
        ],
        "Port Number" => [
            "Portnummer",
            "Numéro de port",
            "Número de puerto",
            "Numero porta",
            "Número da porta",
            "Номер порта",
        ],
        "Select Download Folder" => [
            "Download-Ordner auswählen",
            "Sélectionner le dossier de téléchargement",
            "Seleccionar carpeta de descargas",
            "Seleziona cartella di download",
            "Selecionar pasta de transferências",
            "Выберите папку загрузок",
        ],
        "Rename Device" => [
            "Gerät umbenennen",
            "Renommer l'appareil",
            "Renombrar dispositivo",
            "Rinomina dispositivo",
            "Renomear dispositivo",
            "Переименовать устройство",
        ],
        "Who can share:" => [
            "Wer teilen kann:",
            "Qui peut partager :",
            "Quién puede compartir:",
            "Chi può condividere:",
            "Quem pode partilhar:",
            "Кто может делиться:",
        ],
        "Transfer History" => [
            "Übertragungsverlauf",
            "Historique des transferts",
            "Historial de transferencias",
            "Cronologia trasferimenti",
            "Histórico de transferências",
            "История передач",
        ],
        "History" => [
            "Verlauf",
            "Historique",
            "Historial",
            "Cronologia",
            "Histórico",
            "История",
        ],
        "Menu" => ["Menü", "Menu", "Menú", "Menu", "Menu", "Меню"],
        "Preferences" => [
            "Einstellungen",
            "Préférences",
            "Preferencias",
            "Preferenze",
            "Preferências",
            "Настройки",
        ],
        "Rescan Devices" => [
            "Geräte neu suchen",
            "Rechercher les appareils",
            "Buscar dispositivos de nuevo",
            "Cerca dispositivi",
            "Procurar dispositivos novamente",
            "Обновить поиск",
        ],
        "About Relay" => [
            "Über Relay",
            "À propos de Relay",
            "Acerca de Relay",
            "Informazioni su Relay",
            "Sobre o Relay",
            "О программе Relay",
        ],
        "Drag and drop files here or click a device to send" => [
            "Dateien hierher ziehen oder zum Senden auf ein Gerät klicken",
            "Glissez-déposez des fichiers ici ou cliquez sur un appareil pour envoyer",
            "Arrastra archivos aquí o haz clic en un dispositivo para enviar",
            "Trascina i file qui o clicca su un dispositivo per inviare",
            "Arraste ficheiros para aqui ou clique num dispositivo para enviar",
            "Перетащите файлы сюда или нажмите на устройство для отправки",
        ],
        "Clear Selection" => [
            "Auswahl leeren",
            "Effacer la sélection",
            "Limpiar selección",
            "Cancella selezione",
            "Limpar seleção",
            "Очистить выбор",
        ],
        "Nearby Devices" => [
            "Geräte in der Nähe",
            "Appareils à proximité",
            "Dispositivos cercanos",
            "Dispositivi nelle vicinanze",
            "Dispositivos próximos",
            "Устройства рядом",
        ],
        "Looking for nearby devices…" => [
            "Suche nach Geräten in der Nähe…",
            "Recherche d'appareils à proximité…",
            "Buscando dispositivos cercanos…",
            "Ricerca di dispositivi nelle vicinanze…",
            "A procurar dispositivos próximos…",
            "Поиск устройств рядом…",
        ],
        "Make sure Quick Share is turned on and visible on your phone" => [
            "Stellen Sie sicher, dass Quick Share auf Ihrem Telefon aktiviert und sichtbar ist",
            "Assurez-vous que Quick Share est activé et visible sur votre téléphone",
            "Asegúrate de que Quick Share esté activado y visible en tu teléfono",
            "Assicurati che Quick Share sia attivo e visibile sul telefono",
            "Certifique-se de que o Quick Share está ativo e visível no telemóvel",
            "Убедитесь, что Quick Share включён и видим на вашем телефоне",
        ],
        "Select Files" => [
            "Dateien auswählen",
            "Sélectionner des fichiers",
            "Seleccionar archivos",
            "Seleziona file",
            "Selecionar ficheiros",
            "Выбрать файлы",
        ],
        "Preferences updated" => [
            "Einstellungen aktualisiert",
            "Préférences mises à jour",
            "Preferencias actualizadas",
            "Preferenze aggiornate",
            "Preferências atualizadas",
            "Настройки обновлены",
        ],
        "Rescanning nearby devices…" => [
            "Suche nach Geräten in der Nähe wird wiederholt…",
            "Nouvelle recherche d'appareils à proximité…",
            "Buscando dispositivos cercanos de nuevo…",
            "Nuova ricerca dei dispositivi nelle vicinanze…",
            "A procurar dispositivos próximos novamente…",
            "Повторный поиск устройств рядом…",
        ],
        "Select Files to Send" => [
            "Dateien zum Senden auswählen",
            "Sélectionner les fichiers à envoyer",
            "Seleccionar archivos para enviar",
            "Seleziona file da inviare",
            "Selecionar ficheiros para enviar",
            "Выберите файлы для отправки",
        ],
        "Cancel" => [
            "Abbrechen",
            "Annuler",
            "Cancelar",
            "Annulla",
            "Cancelar",
            "Отмена",
        ],
        "Save" => [
            "Speichern",
            "Enregistrer",
            "Guardar",
            "Salva",
            "Guardar",
            "Сохранить",
        ],
        "Device" => [
            "Gerät",
            "Appareil",
            "Dispositivo",
            "Dispositivo",
            "Dispositivo",
            "Устройство",
        ],
        "files" => [
            "Dateien",
            "fichiers",
            "archivos",
            "file",
            "ficheiros",
            "файлов",
        ],
        "Connecting to" => [
            "Verbinde mit",
            "Connexion à",
            "Conectando con",
            "Connessione a",
            "A ligar a",
            "Подключение к",
        ],
        "Text copied to clipboard" => [
            "Text in die Zwischenablage kopiert",
            "Texte copié dans le presse-papiers",
            "Texto copiado al portapapeles",
            "Testo copiato negli appunti",
            "Texto copiado para a área de transferência",
            "Текст скопирован в буфер обмена",
        ],
        "No Transfers Yet" => [
            "Noch keine Übertragungen",
            "Aucun transfert pour le moment",
            "Aún no hay transferencias",
            "Nessun trasferimento",
            "Ainda sem transferências",
            "Передач пока нет",
        ],
        "Open Link" => [
            "Link öffnen",
            "Ouvrir le lien",
            "Abrir enlace",
            "Apri link",
            "Abrir ligação",
            "Открыть ссылку",
        ],
        "Open Folder" => [
            "Ordner öffnen",
            "Ouvrir le dossier",
            "Abrir carpeta",
            "Apri cartella",
            "Abrir pasta",
            "Открыть папку",
        ],
        "Incoming Share" => [
            "Eingehende Freigabe",
            "Partage entrant",
            "Compartido entrante",
            "Condivisione in arrivo",
            "Partilha recebida",
            "Входящая передача",
        ],
        "Decline" => [
            "Ablehnen",
            "Refuser",
            "Rechazar",
            "Rifiuta",
            "Recusar",
            "Отклонить",
        ],
        "Accept" => [
            "Annehmen",
            "Accepter",
            "Aceptar",
            "Accetta",
            "Aceitar",
            "Принять",
        ],
        "Connecting…" => [
            "Verbinde…",
            "Connexion…",
            "Conectando…",
            "Connessione…",
            "A ligar…",
            "Подключение…",
        ],
        "Receiving" => [
            "Empfangen",
            "Réception",
            "Recibiendo",
            "Ricezione",
            "A receber",
            "Получение",
        ],
        "Sending" => [
            "Senden",
            "Envoi",
            "Enviando",
            "Invio",
            "A enviar",
            "Отправка",
        ],
        "Completed" => [
            "Abgeschlossen",
            "Terminé",
            "Completado",
            "Completato",
            "Concluído",
            "Завершено",
        ],
        "Cancelled" => [
            "Abgebrochen",
            "Annulé",
            "Cancelado",
            "Annullato",
            "Cancelado",
            "Отменено",
        ],
        "Disconnected" => [
            "Getrennt",
            "Déconnecté",
            "Desconectado",
            "Disconnesso",
            "Desligado",
            "Отключено",
        ],
        "Receive Files" => [
            "Dateien empfangen",
            "Recevoir des fichiers",
            "Recibir archivos",
            "Ricevi file",
            "Receber ficheiros",
            "Принять файлы",
        ],
        "Send Files" => [
            "Dateien senden",
            "Envoyer des fichiers",
            "Enviar archivos",
            "Invia file",
            "Enviar ficheiros",
            "Отправить файлы",
        ],
        "Ready to Receive" => [
            "Empfangsbereit",
            "Prêt à recevoir",
            "Listo para recibir",
            "Pronto a ricevere",
            "Pronto para receber",
            "Готово к приёму",
        ],
        "Waiting for incoming transfers. Make sure your device is visible above." => [
            "Warten auf eingehende Übertragungen. Stellen Sie sicher, dass Ihr Gerät oben sichtbar ist.",
            "En attente de transferts entrants. Assurez-vous que votre appareil est visible ci-dessus.",
            "Esperando transferencias entrantes. Asegúrate de que tu dispositivo sea visible arriba.",
            "In attesa di trasferimenti in arrivo. Assicurati che il tuo dispositivo sia visibile sopra.",
            "A aguardar transferências. Certifique-se de que o dispositivo está visível acima.",
            "Ожидание входящих передач. Убедитесь, что ваше устройство видимо выше.",
        ],
        "Listening via BLE & Wi-Fi…" => [
            "Warten über BLE & WLAN…",
            "Écoute via BLE et Wi-Fi…",
            "Escuchando por BLE y Wi-Fi…",
            "In ascolto via BLE e Wi-Fi…",
            "A escutar por BLE e Wi-Fi…",
            "Ожидание по BLE и Wi-Fi…",
        ],
        "Everyone" => [
            "Alle",
            "Tout le monde",
            "Todos",
            "Tutti",
            "Todos",
            "Все",
        ],
        "Hidden" => [
            "Verborgen",
            "Masqué",
            "Oculto",
            "Nascosto",
            "Oculto",
            "Скрыто",
        ],
        "Only 60 s" => [
            "Nur 60 s",
            "60 s seulement",
            "Solo 60 s",
            "Solo 60 s",
            "Apenas 60 s",
            "Только 60 с",
        ],
        "Rejected" => [
            "Abgelehnt",
            "Refusé",
            "Rechazado",
            "Rifiutato",
            "Rejeitado",
            "Отклонено",
        ],
        "Copy" => [
            "Kopieren",
            "Copier",
            "Copiar",
            "Copia",
            "Copiar",
            "Копировать",
        ],
        "Unknown Device" => [
            "Unbekanntes Gerät",
            "Appareil inconnu",
            "Dispositivo desconocido",
            "Dispositivo sconosciuto",
            "Dispositivo desconhecido",
            "Неизвестное устройство",
        ],
        "File transfer" => [
            "Dateiübertragung",
            "Transfert de fichier",
            "Transferencia de archivos",
            "Trasferimento file",
            "Transferência de ficheiros",
            "Передача файлов",
        ],
        "Text" => [
            "Text",
            "Texte",
            "Texto",
            "Testo",
            "Texto",
            "Текст",
        ],
        "Waiting for approval…" => [
            "Warte auf Bestätigung…",
            "En attente d'approbation…",
            "Esperando aprobación…",
            "In attesa di approvazione…",
            "A aguardar aprovação…",
            "Ожидание подтверждения…",
        ],
        "Preparing Wi-Fi…" => [
            "WLAN wird vorbereitet…",
            "Préparation du Wi-Fi…",
            "Preparando Wi-Fi…",
            "Preparazione Wi-Fi…",
            "A preparar Wi-Fi…",
            "Подготовка Wi-Fi…",
        ],
        "Click a device below to send" => [
            "Zum Senden unten auf ein Gerät klicken",
            "Cliquez sur un appareil ci-dessous pour envoyer",
            "Haz clic en un dispositivo abajo para enviar",
            "Clicca su un dispositivo qui sotto per inviare",
            "Clique num dispositivo abaixo para enviar",
            "Нажмите на устройство ниже для отправки",
        ],
        "Your device is hidden" => [
            "Ihr Gerät ist verborgen",
            "Votre appareil est masqué",
            "Tu dispositivo está oculto",
            "Il tuo dispositivo è nascosto",
            "O seu dispositivo está oculto",
            "Ваше устройство скрыто",
        ],
        "Make Visible" => [
            "Sichtbar machen",
            "Rendre visible",
            "Hacer visible",
            "Rendi visibile",
            "Tornar visível",
            "Сделать видимым",
        ],
        "Open Relay" => [
            "Relay öffnen",
            "Ouvrir Relay",
            "Abrir Relay",
            "Apri Relay",
            "Abrir Relay",
            "Открыть Relay",
        ],
        "Receiving: On (Everyone)" => [
            "Empfang: Ein (Alle)",
            "Réception : Activée (Tous)",
            "Recepción: Activada (Todos)",
            "Ricezione: Attiva (Tutti)",
            "Receção: Ativa (Todos)",
            "Приём: Вкл. (Все)",
        ],
        "Receiving: 60 s" => [
            "Empfang: 60 s",
            "Réception : 60 s",
            "Recepción: 60 s",
            "Ricezione: 60 s",
            "Receção: 60 s",
            "Приём: 60 с",
        ],
        "Receiving: Off (Hidden)" => [
            "Empfang: Aus (Verborgen)",
            "Réception : Désactivée (Masqué)",
            "Recepción: Desactivada (Oculto)",
            "Ricezione: Disattiva (Nascosto)",
            "Receção: Desativa (Oculto)",
            "Приём: Выкл. (Скрыто)",
        ],
        "Quit Relay" => [
            "Relay beenden",
            "Quitter Relay",
            "Salir de Relay",
            "Esci da Relay",
            "Sair do Relay",
            "Выйти из Relay",
        ],
        "Open File" => [
            "Datei öffnen",
            "Ouvrir le fichier",
            "Abrir archivo",
            "Apri file",
            "Abrir ficheiro",
            "Открыть файл",
        ],
        "Transfer Completed" => [
            "Übertragung abgeschlossen",
            "Transfert terminé",
            "Transferencia completada",
            "Trasferimento completato",
            "Transferência concluída",
            "Передача завершена",
        ],
        "Securing connection…" => [
            "Verbindung wird gesichert…",
            "Sécurisation de la connexion…",
            "Asegurando la conexión…",
            "Protezione connessione…",
            "A proteger a ligação…",
            "Защита соединения…",
        ],
        "Joining Wi-Fi Direct…" => [
            "Wi-Fi Direct wird verbunden…",
            "Connexion à Wi-Fi Direct…",
            "Conectando a Wi-Fi Direct…",
            "Connessione a Wi-Fi Direct…",
            "A ligar ao Wi-Fi Direct…",
            "Подключение к Wi-Fi Direct…",
        ],
        "Starting transfer shortly…" => [
            "Übertragung startet gleich…",
            "Démarrage imminent du transfert…",
            "La transferencia comenzará pronto…",
            "Avvio trasferimento a breve…",
            "A iniciar transferência em breve…",
            "Передача скоро начнётся…",
        ],
        "Connected · Preparing Wi-Fi Direct…" => [
            "Verbunden · Wi-Fi Direct wird vorbereitet…",
            "Connecté · Préparation de Wi-Fi Direct…",
            "Conectado · Preparando Wi-Fi Direct…",
            "Connesso · Preparazione Wi-Fi Direct…",
            "Ligado · A preparar Wi-Fi Direct…",
            "Подключено · Подготовка Wi-Fi Direct…",
        ],
        "Select this computer in Quick Share on your phone" => [
            "Wählen Sie diesen Computer in Quick Share auf Ihrem Telefon",
            "Sélectionnez cet ordinateur dans Quick Share sur votre téléphone",
            "Selecciona este equipo en Quick Share en tu teléfono",
            "Seleziona questo computer in Quick Share sul telefono",
            "Selecione este computador no Quick Share do telemóvel",
            "Выберите этот компьютер в Quick Share на телефоне",
        ],
        "60 s" => [
            "60 s",
            "60 s",
            "60 s",
            "60 s",
            "60 s",
            "60 с",
        ],
        _ => return None,
    };

    Some(row[idx])
}
