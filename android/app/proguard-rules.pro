# The JNI library calls VorkStorage.connect() by name.
-keep class org.vork.contacts.VorkStorage { public static int connect(); }
