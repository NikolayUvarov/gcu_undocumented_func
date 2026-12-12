// LAYER 195
// Telegram User API TL schema subset for MIND Core `tgtxt` Stage 2 (253-COM-0015;
// `issues/253-telegram-and-whatsapp-text-client.md` §2).
// Covers `help.getConfig`, `auth.sendCode`, `auth.signIn`, `account.getPassword`, `auth.checkPassword`,
// `auth.exportLoginToken`, `messages.getDialogs`, `messages.getHistory`, `messages.sendMessage`, `messages.sendMedia`,
// `updates.getState`, `updates.getDifference`, `messages.readHistory`, `messages.editMessage`,
// `messages.deleteMessages`, `upload.saveFilePart`, and `upload.getFile`.

---types---

dcOption flags:# ipv6:flags.0?true media_only:flags.1?true tcpo_only:flags.2?true cdn:flags.3?true static_addr:flags.4?true id:int ip_address:string port:int = DcOption;
config flags:# date:int expires:int test_mode:Bool this_dc:int dc_options:Vector<DcOption> chat_size_max:int message_length_max:int = Config;

codeSettings flags:# allow_flashcall:flags.0?true current_number:flags.1?true allow_app_hash:flags.4?true = CodeSettings;
auth.sentCodeTypeApp length:int = auth.SentCodeType;
auth.sentCodeTypeSms length:int = auth.SentCodeType;
auth.sentCode flags:# type:auth.SentCodeType phone_code_hash:string timeout:flags.2?int = auth.SentCode;

user flags:# self_user:flags.10?true contact:flags.11?true bot:flags.14?true id:long access_hash:flags.0?long first_name:flags.1?string last_name:flags.2?string username:flags.3?string phone:flags.4?string = User;
chat flags:# creator:flags.0?true deactivated:flags.5?true id:long title:string participants_count:int date:int = Chat;
channel flags:# creator:flags.0?true broadcast:flags.5?true megagroup:flags.8?true id:long access_hash:flags.13?long title:string username:flags.6?string date:int = Chat;

auth.authorization flags:# tmp_sessions:flags.0?int user:User = auth.Authorization;
auth.authorizationSignUpRequired flags:# = auth.Authorization;

passwordKdfAlgoUnknown = PasswordKdfAlgo;
passwordKdfAlgoSHA256SHA256PBKDF2HMACSHA512iter100000SHA256ModPow salt1:bytes salt2:bytes g:int p:bytes = PasswordKdfAlgo;
account.password flags:# has_password:flags.2?true current_algo:flags.2?PasswordKdfAlgo srp_B:flags.2?bytes srp_id:flags.2?long hint:flags.3?string = account.Password;

inputCheckPasswordEmpty = InputCheckPasswordSRP;
inputCheckPasswordSRP srp_id:long A:bytes M1:bytes = InputCheckPasswordSRP;

auth.loginToken expires:int token:bytes = auth.LoginToken;
auth.loginTokenMigrateTo dc_id:int token:bytes = auth.LoginToken;
auth.loginTokenSuccess authorization:auth.Authorization = auth.LoginToken;

inputPeerEmpty = InputPeer;
inputPeerSelf = InputPeer;
inputPeerUser user_id:long access_hash:long = InputPeer;
inputPeerChat chat_id:long = InputPeer;
inputPeerChannel channel_id:long access_hash:long = InputPeer;

peerUser user_id:long = Peer;
peerChat chat_id:long = Peer;
peerChannel channel_id:long = Peer;

messageReplyHeader flags:# reply_to_msg_id:flags.4?int = MessageReplyHeader;

documentAttributeFilename file_name:string = DocumentAttribute;
document flags:# id:long access_hash:long file_reference:bytes date:int mime_type:string size:long dc_id:int attributes:Vector<DocumentAttribute> = Document;
messageMediaEmpty = MessageMedia;
messageMediaDocument flags:# document:flags.0?Document = MessageMedia;

message flags:# out:flags.1?true id:int from_id:flags.8?Peer peer_id:Peer reply_to:flags.3?MessageReplyHeader date:int message:string media:flags.9?MessageMedia edit_date:flags.15?int = Message;
messageEmpty flags:# id:int peer_id:flags.0?Peer = Message;

dialog flags:# pinned:flags.2?true peer:Peer top_message:int read_inbox_max_id:int read_outbox_max_id:int unread_count:int = Dialog;

messages.dialogs dialogs:Vector<Dialog> messages:Vector<Message> chats:Vector<Chat> users:Vector<User> = messages.Dialogs;
messages.dialogsSlice count:int dialogs:Vector<Dialog> messages:Vector<Message> chats:Vector<Chat> users:Vector<User> = messages.Dialogs;

messages.messages messages:Vector<Message> chats:Vector<Chat> users:Vector<User> = messages.Messages;
messages.messagesSlice count:int messages:Vector<Message> chats:Vector<Chat> users:Vector<User> = messages.Messages;

messages.affectedMessages pts:int pts_count:int = messages.AffectedMessages;
messages.affectedHistory pts:int pts_count:int offset:int = messages.AffectedHistory;

updates.state pts:int qts:int date:int seq:int unread_count:int = updates.State;

updateNewMessage message:Message pts:int pts_count:int = Update;
updateEditMessage message:Message pts:int pts_count:int = Update;
updateDeleteMessages messages:Vector<int> pts:int pts_count:int = Update;
updateMessageID id:int random_id:long = Update;

updates updates:Vector<Update> users:Vector<User> chats:Vector<Chat> date:int seq:int = Updates;
updateShortSentMessage flags:# out:flags.1?true id:int pts:int pts_count:int date:int = Updates;

updates.differenceEmpty date:int seq:int = updates.Difference;
updates.difference new_messages:Vector<Message> other_updates:Vector<Update> chats:Vector<Chat> users:Vector<User> state:updates.State = updates.Difference;

inputFile id:long parts:int name:string md5_checksum:string = InputFile;
inputMediaUploadedDocument flags:# file:InputFile mime_type:string attributes:Vector<DocumentAttribute> = InputMedia;

inputFileLocation volume_id:long local_id:int secret:long file_reference:bytes = InputFileLocation;
inputDocumentFileLocation id:long access_hash:long file_reference:bytes thumb_size:string = InputFileLocation;

storage.fileUnknown = storage.FileType;
storage.filePartial = storage.FileType;
storage.fileJpeg = storage.FileType;
storage.filePng = storage.FileType;
storage.filePdf = storage.FileType;
upload.file type:storage.FileType mtime:int bytes:bytes = upload.File;

---functions---

help.getConfig = Config;

auth.sendCode phone_number:string api_id:int api_hash:string settings:CodeSettings = auth.SentCode;
auth.signIn flags:# phone_number:string phone_code_hash:string phone_code:flags.0?string = auth.Authorization;
account.getPassword = account.Password;
auth.checkPassword password:InputCheckPasswordSRP = auth.Authorization;
auth.exportLoginToken api_id:int api_hash:string except_ids:Vector<long> = auth.LoginToken;

messages.getDialogs flags:# exclude_pinned:flags.0?true offset_date:int offset_id:int offset_peer:InputPeer limit:int hash:long = messages.Dialogs;
messages.getHistory peer:InputPeer offset_id:int offset_date:int add_offset:int limit:int max_id:int min_id:int hash:long = messages.Messages;
messages.sendMessage flags:# no_webpage:flags.1?true silent:flags.5?true peer:InputPeer reply_to:flags.0?MessageReplyHeader message:string random_id:long = Updates;
messages.sendMedia flags:# silent:flags.5?true peer:InputPeer reply_to:flags.0?MessageReplyHeader media:InputMedia message:string random_id:long = Updates;

updates.getState = updates.State;
updates.getDifference flags:# pts:int pts_limit:flags.1?int pts_total_limit:flags.0?int date:int qts:int qts_limit:flags.2?int = updates.Difference;

messages.readHistory peer:InputPeer max_id:int = messages.AffectedMessages;
messages.editMessage flags:# no_webpage:flags.1?true peer:InputPeer id:int message:flags.11?string = Updates;
messages.deleteMessages flags:# revoke:flags.0?true id:Vector<int> = messages.AffectedMessages;

upload.saveFilePart file_id:long file_part:int bytes:bytes = Bool;
upload.getFile flags:# precise:flags.0?true cdn_supported:flags.1?true location:InputFileLocation offset:long limit:int = upload.File;
