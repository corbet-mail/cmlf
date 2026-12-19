require ["fileinto", "variables", "mailbox", "envelope"];

# plusaddress-autofolder: declared by cmlf (rules/plusaddress-autofolder.sieve); cmlf-sieve-apply replaces an older text of this script on the accounts.
# Plus-address filing. Mail to name+a+b+c@domain is filed into the folder path a/b/c: a is a folder of its own, b a subfolder of a, c a subfolder of b, and so on
# to any depth; every missing level is created. The recipient is the ENVELOPE recipient (the address the mail was sent to, also when it came by Bcc or through a
# list), not the To header. Mail to a plain address has no detail and stays in the Inbox.
# The detail is taken from the whole address (everything between the FIRST "+" and the "@"), not with `:detail`: the interpreter's `:detail` is only the part after the
# LAST "+" (user+a+b+c would give "c"). An envelope recipient with a blank, a quote or a non-ASCII character is not shown to a script by the interpreter at all; such mail
# stays in the Inbox.
# The folder path the server builds from the name is separated by "/" and is case-insensitive (an existing Paypal is reused for paypal). The rule never drops or
# bounces mail: what it cannot file as written it files as near as it can, and a name the server refuses leaves the mail in the Inbox.
#   - a level that is empty (a++b, +a, a+) is left out;
#   - a "/" inside a level becomes "_" (the server splits names at "/", which would make a level);
#   - below the 10th level (the server's maxMailboxDepth, brh-fra-k8s/mail/plan/Email.json) the remaining levels join the 10th with "+".
# At most 12 passes of "//" -> "/" are needed to close any run of empty levels in a name of the longest size a script variable holds (4096).
if envelope :all :matches "to" "*+*@*" {
    set "path" "${2}";
    set :replace "/" "_" "path" "${path}";
    set :replace "+" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    set :replace "//" "/" "path" "${path}";
    if string :matches "${path}" "/*" {
        set "path" "${1}";
    }
    if string :matches "${path}" "*/" {
        set "path" "${1}";
    }
    if string :matches "${path}" "*/*/*/*/*/*/*/*/*/*/*" {
        set :replace "/" "+" "rest" "${11}";
        set "path" "${1}/${2}/${3}/${4}/${5}/${6}/${7}/${8}/${9}/${10}+${rest}";
    }
    if not string :is "${path}" "" {
        fileinto :create "${path}";
    }
}
